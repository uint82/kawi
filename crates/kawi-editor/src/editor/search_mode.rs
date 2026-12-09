use super::{Editor, SearchStatus};
use crate::matcher::Query;
use crate::mode::Mode;
use crate::search::{self, SearchOutcome};
use crate::search_stat;

impl Editor {
    pub(super) fn cancel_search(&mut self) {
        self.record_search_history();
        if !self.search.text().is_empty() {
            self.search_last = self.search.text().to_string();
        }
        if let Some((row, col)) = self.search_origin {
            self.cursor.set_position(row, col);
            self.viewport
                .place_top(self.search_view_top, self.buffer.line_count());
        }
        self.search_origin = None;
        self.search_status = None;
        self.mode = Mode::Normal;
    }

    pub fn confirm_search(&mut self) -> Option<SearchOutcome> {
        if self.mode == Mode::Search {
            self.mode = Mode::Normal;
        }
        if self.search.text().is_empty() {
            if self.search_last.is_empty() {
                self.search_status = None;
                return self.missing_search_outcome();
            }
            let last = self.search_last.clone();
            self.search.replace(&last);
        } else {
            self.record_search_history();
            self.search_last = self.search.text().to_string();
        }
        self.search_forward = self.search_prompt_forward;
        match self.execute_search() {
            SearchOutcome::Found { wrapped } => {
                if let Some(origin) = self.search_origin {
                    self.set_pcmark_at(origin);
                }
                Some(SearchOutcome::Found { wrapped })
            }
            SearchOutcome::Missing => self.missing_search_outcome(),
        }
    }

    fn execute_search(&mut self) -> SearchOutcome {
        if let Some((row, col)) = self.search_origin {
            self.cursor.set_position(row, col);
        }
        self.viewport
            .place_top(self.search_view_top, self.buffer.line_count());
        if self.search_forward {
            self.search_next()
        } else {
            self.search_prev()
        }
    }

    fn missing_search_outcome(&mut self) -> Option<SearchOutcome> {
        if let Some((row, col)) = self.search_origin {
            self.cursor.set_position(row, col);
            self.viewport
                .place_top(self.search_view_top, self.buffer.line_count());
            self.remember_wanted_column();
        }
        Some(SearchOutcome::Missing)
    }

    pub(super) fn delete_search_char(&mut self) {
        if self.mode != Mode::Search {
            return;
        }
        if self.search.text().is_empty() {
            self.cancel_search();
            return;
        }
        self.search_history.mark_edited();
        self.search.pop();
        self.jump_to_first_result();
    }

    pub(super) fn enter_search(&mut self, forward: bool) {
        self.search_prompt_forward = forward;
        self.search_view_top = self.view_top();
        self.search_origin = Some((self.cursor.row(), self.cursor.col()));
        self.search.clear();
        self.search_history.reset_browse();
        self.search_no_smartcase = false;
        self.search_status = None;
        self.mode = Mode::Search;
    }

    fn highlight_target(&self) -> Option<(&str, (usize, usize))> {
        if self.mode == Mode::Search && !self.search.text().is_empty() {
            return Some((self.search.text(), (self.cursor.row(), self.cursor.col())));
        }
        match &self.search_status {
            Some(status) if status.revision == self.buffer.revision() => {
                Some((self.search.text(), status.current))
            }
            _ => None,
        }
    }

    pub(super) fn jump_to_first_result(&mut self) {
        let origin = self
            .search_origin
            .unwrap_or((self.cursor.row(), self.cursor.col()));
        let query = self.search_query();
        let found = if self.search_prompt_forward {
            let from = (origin.0, origin.1.saturating_add(1));
            search::find_first_from(&self.buffer, &query, from.0, from.1)
                .or_else(|| search::find_first_from(&self.buffer, &query, 0, 0))
        } else {
            search::find_prev(&self.buffer, &query, origin.0, origin.1).map(|(pos, _)| pos)
        };
        self.viewport
            .place_top(self.search_view_top, self.buffer.line_count());
        match found {
            Some((row, col)) => self.cursor.set_position(row, col),
            None => self.cursor.set_position(origin.0, origin.1),
        }
        self.remember_wanted_column();
    }

    fn mark_current(
        &self,
        mut span: search::MatchSpan,
        anchor: (usize, usize),
    ) -> search::MatchSpan {
        span.current = (span.row, span.start) == anchor;
        span
    }

    pub fn next_match(&mut self) -> SearchOutcome {
        self.match_step(true)
    }

    fn place_search_result(&mut self, row: usize, col: usize, wrapped: bool) -> SearchOutcome {
        self.cursor.set_position(row, col);
        self.remember_wanted_column();
        self.refresh_search_status(wrapped);
        SearchOutcome::Found { wrapped }
    }

    pub fn prev_match(&mut self) -> SearchOutcome {
        self.match_step(false)
    }

    fn match_step(&mut self, same_direction: bool) -> SearchOutcome {
        let before = (self.cursor.row(), self.cursor.col());
        let forward = self.search_forward == same_direction;
        let outcome = if forward {
            self.search_next()
        } else {
            self.search_prev()
        };
        if matches!(outcome, SearchOutcome::Found { .. }) {
            self.set_pcmark_at(before);
        }
        outcome
    }

    pub(super) fn push_search_char(&mut self, c: char) {
        if self.mode != Mode::Search {
            return;
        }
        self.search_history.mark_edited();
        self.search.push(c);
        self.jump_to_first_result();
    }

    fn refresh_search_status(&mut self, wrapped: bool) {
        let pattern = self.search.text().to_string();
        if pattern.is_empty() {
            self.search_status = None;
            return;
        }
        let revision = self.buffer.revision();
        let query = self.search_query();
        let stat = search_stat::search_stat(
            &self.buffer,
            &query,
            self.cursor.row(),
            self.cursor.col(),
            search_stat::MATCH_STAT_MAX,
            search_stat::MATCH_STAT_TIMEOUT,
        );
        if stat.total == 0 {
            self.search_status = None;
            return;
        }
        self.search_status = Some(SearchStatus {
            index: stat.current,
            total: stat.total,
            kind: stat.kind,
            wrapped,
            revision,
            current: (self.cursor.row(), self.cursor.col()),
        });
    }

    pub fn search_next(&mut self) -> SearchOutcome {
        self.step_search(true)
    }

    pub fn search_prev(&mut self) -> SearchOutcome {
        self.step_search(false)
    }

    pub fn set_ignorecase(&mut self, ignorecase: bool) {
        self.ignorecase = ignorecase;
        self.search_status = None;
    }

    pub fn set_smartcase(&mut self, smartcase: bool) {
        self.smartcase = smartcase;
        self.search_status = None;
    }

    pub fn ignorecase(&self) -> bool {
        self.ignorecase
    }

    pub fn smartcase(&self) -> bool {
        self.smartcase
    }

    pub(super) fn search_sensitive(&self, pattern: &str) -> bool {
        if !self.ignorecase {
            return true;
        }
        let smartcase = self.smartcase && !self.search_no_smartcase;
        smartcase && pattern.chars().any(char::is_uppercase)
    }

    fn search_query(&self) -> Query {
        self.query_for(self.search.text())
    }

    fn query_for(&self, pattern: &str) -> Query {
        let (literal, whole_word) = search::strip_word_atoms(pattern);
        Query::new(&literal, self.search_sensitive(pattern), whole_word)
    }

    pub fn search_spans(&self, top: usize, height: usize) -> Vec<search::MatchSpan> {
        let (pattern, anchor) = match self.highlight_target() {
            Some(target) => target,
            None => return Vec::new(),
        };
        let query = self.query_for(pattern);
        search::collect_matches(&self.buffer, &query, top, top.saturating_add(height))
            .into_iter()
            .map(|span| self.mark_current(span, anchor))
            .collect()
    }

    fn step_search(&mut self, forward: bool) -> SearchOutcome {
        if self.search.text().is_empty() {
            return SearchOutcome::Missing;
        }
        let query = self.search_query();
        let found = if forward {
            search::find_next(&self.buffer, &query, self.cursor.row(), self.cursor.col())
        } else {
            search::find_prev(&self.buffer, &query, self.cursor.row(), self.cursor.col())
        };
        match found {
            Some(((row, col), wrapped)) => self.place_search_result(row, col, wrapped),
            None => SearchOutcome::Missing,
        }
    }
}

pub(super) fn status_line(forward: bool, pattern: &str, status: &SearchStatus) -> String {
    let delimiter = if forward { '/' } else { '?' };
    let counts = counts_text(status);
    let prefix = if status.wrapped { "W " } else { "" };
    format!("{prefix}{delimiter}{pattern} {counts}")
}

pub(super) fn counts_text(status: &SearchStatus) -> String {
    match status.kind {
        search_stat::MatchStatKind::TimedOut => "[?/??]".to_string(),
        search_stat::MatchStatKind::Capped if status.index > search_stat::MATCH_STAT_MAX => {
            format!("[>{0}/>{0}]", search_stat::MATCH_STAT_MAX)
        }
        search_stat::MatchStatKind::Capped => {
            format!("[{}/>{}]", status.index, search_stat::MATCH_STAT_MAX)
        }
        search_stat::MatchStatKind::Complete => format!("[{}/{}]", status.index, status.total),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::Action;
    use kawi_buffer::Buffer;

    fn editor_with(text: &str) -> Editor {
        Editor::new(Buffer::from_string(text))
    }

    #[test]
    fn search_backspace_empty_cancels() {
        let mut e = editor_with("foo");
        e.apply(Action::EnterSearch);
        e.apply(Action::DeleteSearchChar);
        assert_eq!(e.mode(), Mode::Normal);
        assert_eq!(e.search_prompt(), None);
    }

    #[test]
    fn search_cancel_clears_status() {
        let mut e = editor_with("foo bar foo");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        e.apply(Action::EnterSearch);
        e.apply(Action::CancelSearch);
        assert_eq!(e.search_status_text(), None);
    }

    #[test]
    fn search_cancel_restores_origin() {
        let mut e = editor_with("foo bar foo");
        e.apply(Action::MoveRight);
        e.apply(Action::MoveRight);
        e.apply(Action::MoveRight);
        e.apply(Action::MoveRight);
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::CancelSearch);
        assert_eq!(e.mode(), Mode::Normal);
        assert_eq!((e.row(), e.col()), (0, 4));
    }

    #[test]
    fn search_confirm_shows_status() {
        let mut e = editor_with("foo bar foo");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        assert_eq!(
            e.confirm_search(),
            Some(SearchOutcome::Found { wrapped: false })
        );
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [1/1]"));
    }

    #[test]
    fn search_confirm_stays_put() {
        let mut e = editor_with("foo bar foo");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.mode(), Mode::Normal);
        assert_eq!((e.row(), e.col()), (0, 5));
    }

    #[test]
    fn search_confirm_without_match_is_missing() {
        let mut e = editor_with("foo");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('z'));
        assert_eq!(e.confirm_search(), Some(SearchOutcome::Missing));
        assert_eq!(e.search_status_text(), None);
    }

    #[test]
    fn search_next_refreshes_status() {
        let mut e = editor_with("ar ar ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 3));
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [2/3]"));
        assert_eq!(e.search_next(), SearchOutcome::Found { wrapped: false });
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [3/3]"));
        assert_eq!(e.search_prev(), SearchOutcome::Found { wrapped: false });
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [2/3]"));
    }

    #[test]
    fn search_next_reports_wrap() {
        let mut e = editor_with("ar ar ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_next(), SearchOutcome::Found { wrapped: false });
        assert_eq!((e.row(), e.col()), (0, 6));
        assert_eq!(e.search_next(), SearchOutcome::Found { wrapped: true });
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn search_prev_wraps_around() {
        let mut e = editor_with("ar ar ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_prev(), SearchOutcome::Found { wrapped: false });
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn search_spans_clear_on_cancel() {
        let mut e = editor_with("ar ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_spans(0, 1).len(), 2);
        e.apply(Action::EnterSearch);
        e.apply(Action::CancelSearch);
        assert!(e.search_spans(0, 1).is_empty());
    }

    #[test]
    fn search_spans_empty_without_pattern() {
        let e = editor_with("ar ar");
        assert!(e.search_spans(0, 2).is_empty());
    }

    #[test]
    fn search_spans_follow_live_typing() {
        let mut e = editor_with("ar ar\nar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        let spans = e.search_spans(0, 2);
        assert_eq!(spans.len(), 3);
        assert!(spans[1].current);
    }

    #[test]
    fn search_spans_mark_current_match() {
        let mut e = editor_with("ar ar\nar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        let spans = e.search_spans(0, 2);
        assert_eq!(spans.len(), 3);
        assert_eq!(
            spans.iter().map(|span| span.current).collect::<Vec<_>>(),
            vec![false, true, false]
        );
        e.apply(Action::NextMatch);
        let spans = e.search_spans(0, 2);
        assert_eq!(
            spans.iter().map(|span| span.current).collect::<Vec<_>>(),
            vec![false, false, true]
        );
    }

    #[test]
    fn search_status_hides_after_edit() {
        let mut e = editor_with("ar ar ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        e.apply(Action::EnterInsert);
        e.apply(Action::InsertChar('x'));
        assert_eq!(e.search_status_text(), None);
        assert_eq!(e.search_next(), SearchOutcome::Found { wrapped: false });
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [3/3]"));
    }

    #[test]
    fn search_status_recaches_new_pattern() {
        let mut e = editor_with("ar foo ar");
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [2/2]"));
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('f'));
        e.apply(Action::PushSearchChar('o'));
        e.apply(Action::PushSearchChar('o'));
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_status_text().as_deref(), Some("W /foo [1/1]"));
        assert_eq!(e.search_next(), SearchOutcome::Found { wrapped: true });
        assert_eq!(e.search_status_text().as_deref(), Some("W /foo [1/1]"));
    }

    #[test]
    fn search_typing_jumps_live() {
        let mut e = editor_with("foo bar foo");
        e.apply(Action::EnterSearch);
        assert_eq!(e.mode(), Mode::Search);
        e.apply(Action::PushSearchChar('a'));
        e.apply(Action::PushSearchChar('r'));
        assert_eq!((e.row(), e.col()), (0, 5));
    }

    #[test]
    fn search_without_pattern_is_missing() {
        let mut e = editor_with("foo");
        assert_eq!(e.search_next(), SearchOutcome::Missing);
        assert_eq!(e.search_prev(), SearchOutcome::Missing);
    }

    #[test]
    fn typed_word_atoms_match_whole_words() {
        let mut e = editor_with("foo foobar foo");
        e.apply(Action::EnterSearch);
        for c in "\\<foo\\>".chars() {
            e.apply(Action::PushSearchChar(c));
        }
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 11));
        e.apply(Action::NextMatch);
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn typed_word_atoms_still_search_literally() {
        let mut e = editor_with("a\\<b\\> a\\<b\\>");
        e.apply(Action::EnterSearch);
        for c in "a\\<b\\>".chars() {
            e.apply(Action::PushSearchChar(c));
        }
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_status_text().as_deref(), Some("/a\\<b\\> [2/2]"));
    }

    fn type_search(editor: &mut Editor, backward: bool, pattern: &str) {
        if backward {
            editor.apply(Action::EnterSearchBackward);
        } else {
            editor.apply(Action::EnterSearch);
        }
        for c in pattern.chars() {
            editor.apply(Action::PushSearchChar(c));
        }
    }

    #[test]
    fn backspace_keeps_empty_search_prompt() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        e.apply(Action::EnterSearch);
        e.apply(Action::PushSearchChar('f'));
        e.apply(Action::PushSearchChar('o'));
        e.apply(Action::DeleteSearchChar);
        e.apply(Action::DeleteSearchChar);
        assert_eq!(e.mode(), Mode::Search);
        assert_eq!(e.search_prompt(), Some(""));
        assert_eq!((e.row(), e.col()), (0, 6));
        e.apply(Action::DeleteSearchChar);
        assert_eq!(e.mode(), Mode::Normal);
        assert_eq!(e.search_prompt(), None);
    }

    #[test]
    fn backward_prompt_uses_question_delimiter() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::EnterSearchBackward);
        assert_eq!(e.search_prompt_delimiter(), '?');
        e.apply(Action::CancelSearch);
        e.apply(Action::EnterSearch);
        assert_eq!(e.search_prompt_delimiter(), '/');
    }

    #[test]
    fn backward_typing_jumps_to_previous_match() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        type_search(&mut e, true, "foo");
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn backward_typing_wraps_to_last_match() {
        let mut e = editor_with("foo x foo");
        type_search(&mut e, true, "foo");
        assert_eq!((e.row(), e.col()), (0, 6));
    }

    #[test]
    fn backward_confirm_sets_direction_and_delimiter() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        type_search(&mut e, true, "foo");
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 0));
        assert_eq!(e.search_status_text().as_deref(), Some("?foo [1/2]"));
        e.apply(Action::NextMatch);
        assert_eq!((e.row(), e.col()), (0, 6));
        e.apply(Action::PrevMatch);
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn empty_backward_search_repeats_last_pattern() {
        let mut e = editor_with("foo x foo");
        type_search(&mut e, false, "foo");
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 6));
        e.apply(Action::EnterSearchBackward);
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 0));
        assert_eq!(e.search_pattern(), "foo");
        assert_eq!(e.search_status_text().as_deref(), Some("?foo [1/2]"));
    }

    #[test]
    fn empty_search_without_pattern_is_missing() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        e.apply(Action::EnterSearchBackward);
        assert_eq!(e.confirm_search(), Some(SearchOutcome::Missing));
        assert_eq!(e.search_pattern(), "");
        assert_eq!((e.row(), e.col()), (0, 6));
    }

    #[test]
    fn cancelled_search_keeps_repeat_pattern() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        type_search(&mut e, true, "foo");
        e.apply(Action::CancelSearch);
        assert_eq!((e.row(), e.col()), (0, 6));
        e.apply(Action::EnterSearchBackward);
        e.apply(Action::ConfirmSearch);
        assert_eq!((e.row(), e.col()), (0, 0));
    }

    #[test]
    fn failed_empty_search_restores_cursor() {
        let mut e = editor_with("foo x foo");
        e.apply(Action::JumpTo(0, 6));
        type_search(&mut e, false, "zzz");
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.confirm_search(), Some(SearchOutcome::Missing));
        e.apply(Action::EnterSearchBackward);
        assert_eq!(e.confirm_search(), Some(SearchOutcome::Missing));
        assert_eq!((e.row(), e.col()), (0, 6));
    }

    fn status_of(index: usize, total: usize, kind: search_stat::MatchStatKind) -> SearchStatus {
        SearchStatus {
            index,
            total,
            kind,
            wrapped: false,
            revision: 0,
            current: (0, 0),
        }
    }

    #[test]
    fn status_line_reports_complete_count() {
        let status = status_of(2, 16, search_stat::MatchStatKind::Complete);
        assert_eq!(status_line(true, "foo", &status), "/foo [2/16]");
    }

    #[test]
    fn count_text_drops_the_pattern() {
        let status = status_of(2, 16, search_stat::MatchStatKind::Complete);
        assert_eq!(counts_text(&status), "[2/16]");
    }

    #[test]
    fn status_line_caps_index_above_max() {
        let status = status_of(2, 1000, search_stat::MatchStatKind::Capped);
        assert_eq!(status_line(false, "foo", &status), "?foo [2/>999]");
    }

    #[test]
    fn status_line_caps_both_sides() {
        let status = status_of(1000, 1000, search_stat::MatchStatKind::Capped);
        assert_eq!(status_line(true, "foo", &status), "/foo [>999/>999]");
    }

    #[test]
    fn status_line_reports_timeout() {
        let status = status_of(0, 0, search_stat::MatchStatKind::TimedOut);
        assert_eq!(status_line(true, "foo", &status), "/foo [?/??]");
    }

    #[test]
    fn status_line_prefixes_wrapped_steps() {
        let mut status = status_of(1, 3, search_stat::MatchStatKind::Complete);
        status.wrapped = true;
        assert_eq!(status_line(true, "foo", &status), "W /foo [1/3]");
    }

    #[test]
    fn status_line_reports_large_editor_counts() {
        let mut e = editor_with("ar ar ar ar ar");
        type_search(&mut e, false, "ar");
        e.apply(Action::ConfirmSearch);
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [2/5]"));
        e.apply(Action::NextMatch);
        assert_eq!(e.search_status_text().as_deref(), Some("/ar [3/5]"));
    }
}
