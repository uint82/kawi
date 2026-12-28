use crate::adapter::Framing;
use crate::candidates::Candidates;
use crate::display::{self, ListState, StatusInfo, Viewport, MAX_ROWS, QUERY_LIMIT_NOTICE};
use crate::filter::{Filter, FilterStep, StepStats};
use crate::parser::Parser;
use crate::query::Query;
use crate::target;
use kawi_plugin_sdk::types::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    Active,
    Complete,
    Incomplete,
}

pub struct Paint {
    pub title: String,
    pub status: String,
    pub selected: u32,
    pub scroll: u32,
    pub lines: Option<Vec<String>>,
}

pub struct SessionState {
    overlay: u64,
    height: u32,
    query: Query,
    filter: Filter,
    viewport: Viewport,
    candidates: Candidates,
    parser: Parser,
    listing: Listing,
    query_limited: bool,
    notice: Option<String>,
}

impl SessionState {
    pub fn new(framing: Framing) -> Self {
        Self {
            overlay: 0,
            height: 0,
            query: Query::new(),
            filter: Filter::new(),
            viewport: Viewport::new(),
            candidates: Candidates::new(),
            parser: Parser::new(framing),
            listing: Listing::Active,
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

    pub fn has_candidates(&self) -> bool {
        !self.candidates.is_empty()
    }

    pub fn has_filter_work(&self) -> bool {
        self.filter.has_pending(&self.candidates)
    }

    pub fn filter_generation(&self) -> u64 {
        self.filter.generation()
    }

    pub fn set_adapter(&mut self, framing: Framing) {
        self.parser = Parser::new(framing);
    }

    pub fn handle_text(&mut self, input: &str) -> Option<Paint> {
        let update = self.query.append_text(input);
        if update.changed {
            self.query_limited = update.limit_reached;
            self.notice = None;
            self.reset_filter();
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
        self.notice = None;
        self.reset_filter();
        Some(self.paint(Some(Vec::new())))
    }

    pub fn handle_clear_query(&mut self) -> Option<Paint> {
        if self.query.clear() {
            self.query_limited = false;
            self.notice = None;
            self.reset_filter();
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
        self.viewport
            .move_by(delta, self.filter.results().len(), page);
        self.paint(None)
    }

    pub fn accept_target(&self) -> Option<String> {
        let results = self.filter.visible_results(self.filter.generation())?;
        let selected = self.viewport.selected()?;
        let key = results.get(selected)?;
        let path = self.candidates.get(key.ordinal)?;
        Some(target::open_path(path))
    }

    pub fn advance_filter(&mut self) -> Option<StepStats> {
        if !self.has_filter_work() {
            return None;
        }
        let generation = self.filter.generation();
        let FilterStep::Current(stats) = self
            .filter
            .next_slice_deferred(generation, &self.candidates)
        else {
            return None;
        };
        Some(stats)
    }

    pub fn results_paint(&mut self) -> Paint {
        self.filter.sync_results();
        let page = display::page_size(self.height);
        self.viewport.clamp(self.filter.results().len(), page);
        self.paint(Some(self.result_lines()))
    }

    pub fn completed_filter_paint(&mut self) -> Paint {
        self.filter.sync_results();
        let lines = self.filter.results().is_empty().then(Vec::new);
        self.paint(lines)
    }

    pub fn handle_output(&mut self, stdout: bool, data: &str, truncated: bool) -> Option<Paint> {
        let was_truncated = self.is_truncated();
        if stdout {
            let paths = self.parser.push(data.as_bytes());
            self.push_paths(paths);
        }
        if truncated {
            self.parser.note_host_truncation();
        }
        self.truncation_changed(was_truncated)
    }

    pub fn finish_stream(&mut self) -> Option<Paint> {
        let was_truncated = self.is_truncated();
        let paths = self.parser.finish();
        self.push_paths(paths);
        self.truncation_changed(was_truncated)
    }

    pub fn mark_complete(&mut self) -> Paint {
        self.listing = Listing::Complete;
        self.paint(None)
    }

    pub fn mark_incomplete(&mut self, notice: Option<String>) -> Paint {
        self.listing = Listing::Incomplete;
        if notice.is_some() {
            self.notice = notice;
        }
        self.paint(None)
    }

    pub fn action_failed(&mut self, prefix: &str, error: &Error) -> Paint {
        let notice = display::notice(prefix, &error.message);
        self.action_failed_with(notice)
    }

    pub fn action_notice(&mut self, prefix: &str, detail: &str) -> Paint {
        let notice = display::notice(prefix, detail);
        self.action_failed_with(notice)
    }

    fn truncation_changed(&self, was_truncated: bool) -> Option<Paint> {
        (!was_truncated && self.is_truncated()).then(|| self.paint(None))
    }

    fn action_failed_with(&mut self, notice: String) -> Paint {
        if self.listing == Listing::Active {
            self.listing = Listing::Incomplete;
        }
        self.notice = Some(notice);
        self.paint(None)
    }

    fn reset_filter(&mut self) {
        self.filter.set_query(self.query.text());
        self.viewport.clear();
    }

    fn push_paths(&mut self, paths: Vec<String>) {
        for path in paths {
            self.candidates.push(&path);
        }
    }

    fn is_truncated(&self) -> bool {
        let flags = self.parser.flags();
        flags.host_truncated || flags.record_overflow || self.candidates.is_truncated()
    }

    fn result_lines(&self) -> Vec<String> {
        self.filter
            .results()
            .iter()
            .take(MAX_ROWS)
            .filter_map(|key| self.candidates.get(key.ordinal))
            .map(display::row)
            .collect()
    }

    fn list_state(&self) -> ListState {
        if self.listing == Listing::Incomplete {
            return ListState::Incomplete;
        }
        if self.listing == Listing::Complete && !self.filter.has_pending(&self.candidates) {
            return ListState::Complete;
        }
        if self.filter.results().is_empty() {
            return ListState::Loading;
        }
        ListState::Partial
    }

    fn notice(&self) -> Option<&str> {
        if self.query_limited {
            return Some(QUERY_LIMIT_NOTICE);
        }
        self.notice.as_deref()
    }

    fn paint(&self, lines: Option<Vec<String>>) -> Paint {
        let selected = self.viewport.selected();
        let info = StatusInfo {
            matches: self.filter.total_matches(),
            shown: self.filter.results().len(),
            selected,
            state: self.list_state(),
            truncated: self.is_truncated(),
            notice: self.notice(),
        };
        Paint {
            title: display::title(self.query.text()),
            status: display::status(&info),
            selected: selected.unwrap_or(0) as u32,
            scroll: self.viewport.scroll() as u32,
            lines,
        }
    }
}

#[cfg(test)]
mod tests;
