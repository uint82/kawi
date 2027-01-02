use kawi_plugin_sdk::types::Error;

use crate::display::{self, ListState, StatusInfo, Viewport, MAX_ROWS, QUERY_LIMIT_NOTICE};
use crate::grep::marks::MarkSet;
use crate::grep::parser::{GrepParser, ParserFlags};
use crate::grep::results::{AcceptedMatch, GrepResults};
use crate::query::Query;
use crate::session::{MoveDirection, Paint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Idle,
    Searching,
    Complete,
    Incomplete,
}

pub struct GrepState {
    overlay: u64,
    height: u32,
    query: Query,
    pub(super) viewport: Viewport,
    pub(super) results: GrepResults,
    pub(super) marks: MarkSet,
    parser: GrepParser,
    pub(super) phase: Phase,
    generation: u64,
    query_limited: bool,
    notice: Option<String>,
}

impl Default for GrepState {
    fn default() -> Self {
        Self::new()
    }
}

impl GrepState {
    pub fn new() -> Self {
        Self {
            overlay: 0,
            height: 0,
            query: Query::new(),
            viewport: Viewport::new(),
            results: GrepResults::new(),
            marks: MarkSet::default(),
            parser: GrepParser::new(),
            phase: Phase::Idle,
            generation: 0,
            query_limited: false,
            notice: None,
        }
    }

    pub fn attach(&mut self, overlay: u64, height: u32) {
        self.overlay = overlay;
        self.height = height;
    }

    pub fn overlay(&self) -> u64 {
        self.overlay
    }

    pub fn initial(&self) -> Paint {
        self.paint(Some(Vec::new()))
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn wants_search(&self) -> bool {
        self.phase == Phase::Searching
    }

    pub fn query_text(&self) -> &str {
        self.query.text()
    }

    pub fn handle_text(&mut self, input: &str) -> Option<Paint> {
        let update = self.query.append_text(input);
        if update.changed {
            self.query_limited = update.limit_reached;
            self.reset_search();
            return Some(self.paint(Some(Vec::new())));
        }
        if update.limit_reached && !self.query_limited {
            self.query_limited = true;
            return Some(self.paint(None));
        }
        None
    }

    pub fn handle_backspace(&mut self) -> Option<Paint> {
        if !self.query.backspace() {
            return None;
        }
        self.query_limited = false;
        self.reset_search();
        Some(self.paint(Some(Vec::new())))
    }

    pub fn handle_clear_query(&mut self) -> Option<Paint> {
        if self.query.clear() {
            self.query_limited = false;
            self.reset_search();
            return Some(self.paint(Some(Vec::new())));
        }
        if self.query_limited {
            self.query_limited = false;
            return Some(self.paint(None));
        }
        None
    }

    pub fn move_selection(&mut self, direction: MoveDirection) -> Paint {
        let page = display::page_size(self.height);
        let delta = match direction {
            MoveDirection::Up => -1,
            MoveDirection::Down => 1,
            MoveDirection::PageUp => -(page as isize),
            MoveDirection::PageDown => page as isize,
        };
        self.viewport.move_by(delta, self.results.len(), page);
        self.paint(None)
    }

    pub fn accept_target(&self) -> Option<AcceptedMatch> {
        self.results.accept(self.viewport.selected()?)
    }

    pub fn handle_output(&mut self, stdout: bool, data: &str, truncated: bool) -> Option<Paint> {
        let was_truncated = self.is_truncated();
        let mut changed = false;
        if stdout {
            let records = self.parser.push(data.as_bytes());
            changed = self.push_records(records);
        }
        if truncated {
            self.parser.note_host_truncation();
        }
        self.paint_after_output(changed, was_truncated)
    }

    pub fn finish_stream(&mut self) -> Option<Paint> {
        let was_truncated = self.is_truncated();
        let records = self.parser.finish();
        let changed = self.push_records(records);
        self.paint_after_output(changed, was_truncated)
    }

    pub fn mark_complete(&mut self) -> Paint {
        self.phase = Phase::Complete;
        self.paint(None)
    }

    pub fn mark_incomplete(&mut self, notice: Option<String>) -> Paint {
        self.phase = Phase::Incomplete;
        if notice.is_some() {
            self.notice = notice;
        }
        self.paint(None)
    }

    pub fn search_failed(&mut self, prefix: &str, error: &Error) -> Paint {
        let notice = display::notice(prefix, &error.message);
        self.mark_incomplete(Some(notice))
    }

    pub fn search_notice(&mut self, prefix: &str, detail: &str) -> Paint {
        let notice = display::notice(prefix, detail);
        self.mark_incomplete(Some(notice))
    }

    pub fn action_failed(&mut self, prefix: &str, error: &Error) -> Paint {
        let notice = display::notice(prefix, &error.message);
        self.action_notice_with(notice)
    }

    pub fn action_notice(&mut self, prefix: &str, detail: &str) -> Paint {
        let notice = display::notice(prefix, detail);
        self.action_notice_with(notice)
    }

    pub fn parser_flags(&self) -> ParserFlags {
        self.parser.flags()
    }

    fn action_notice_with(&mut self, notice: String) -> Paint {
        if self.phase == Phase::Searching {
            self.phase = Phase::Incomplete;
        }
        self.notice = Some(notice);
        self.paint(None)
    }

    fn reset_search(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.results = GrepResults::new();
        self.marks.clear();
        self.parser = GrepParser::new();
        self.viewport.clear();
        self.notice = None;
        self.phase = if self.query.is_empty() {
            Phase::Idle
        } else {
            Phase::Searching
        };
    }

    fn push_records(&mut self, records: Vec<crate::grep::GrepRecord>) -> bool {
        let mut changed = false;
        for record in records {
            changed |= self.results.push(record);
        }
        if changed {
            let page = display::page_size(self.height);
            self.viewport.clamp(self.results.len(), page);
        }
        changed
    }

    fn paint_after_output(&self, changed: bool, was_truncated: bool) -> Option<Paint> {
        if changed {
            return Some(self.paint(Some(self.result_lines())));
        }
        (!was_truncated && self.is_truncated()).then(|| self.paint(None))
    }

    pub(super) fn is_truncated(&self) -> bool {
        let flags = self.parser.flags();
        flags.host_truncated
            || flags.record_overflow
            || flags.malformed
            || self.results.is_truncated()
    }

    pub(super) fn result_lines(&self) -> Vec<String> {
        (0..self.results.len().min(MAX_ROWS))
            .filter_map(|index| self.results.get(index).map(|record| (index, record)))
            .map(|(index, record)| {
                let row = display::grep_row(record.path, record.line, record.column, record.text);
                self.marked_row(index, row)
            })
            .collect()
    }

    fn list_state(&self) -> ListState {
        match self.phase {
            Phase::Idle => ListState::Idle,
            Phase::Incomplete => ListState::Incomplete,
            Phase::Complete => ListState::Complete,
            Phase::Searching if self.results.is_empty() => ListState::Loading,
            Phase::Searching => ListState::Partial,
        }
    }

    fn notice(&self) -> Option<&str> {
        if self.query_limited {
            return Some(QUERY_LIMIT_NOTICE);
        }
        self.notice.as_deref()
    }

    pub(super) fn paint(&self, lines: Option<Vec<String>>) -> Paint {
        let selected = self.viewport.selected();
        let info = StatusInfo {
            matches: self.results.len(),
            shown: self.results.len().min(MAX_ROWS),
            selected,
            state: self.list_state(),
            truncated: self.is_truncated(),
            notice: self.notice(),
        };
        Paint {
            title: display::grep_title(self.query.text()),
            status: self.marked_status(&info),
            selected: selected.unwrap_or(0) as u32,
            scroll: self.viewport.scroll() as u32,
            lines,
        }
    }
}

#[cfg(test)]
mod tests;
