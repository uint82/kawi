use kawi_plugin_sdk::types::{Error, Position, WindowInfo};
use kawi_plugin_sdk::{editor_buffers, editor_buffers_write, editor_control, editor_windows};

use super::{Session, Step, SEARCH_STOP_FAILED_PREFIX};
use crate::grep::AcceptedMatch;
use crate::target;

const OPEN_FAILED_PREFIX: &str = "open failed: ";
const WINDOW_LOOKUP_FAILED_PREFIX: &str = "window lookup failed: ";
const FOCUS_FAILED_PREFIX: &str = "focus failed: ";
const STOP_FAILED_PREFIX: &str = "listing stop failed: ";
const LINE_READ_FAILED_PREFIX: &str = "line read failed: ";
const CURSOR_FAILED_PREFIX: &str = "cursor failed: ";
const NO_WINDOW_MESSAGE: &str = "the opened buffer is not shown in a window";
const MISSING_MATCH_PREFIX: &str = "match missing: ";
const CHANGED_MATCH_PREFIX: &str = "match changed: ";
const MISSING_MATCH_DETAIL: &str = "the matching line is no longer present";
const CHANGED_MATCH_DETAIL: &str = "the file changed since the search";

impl Session {
    pub(super) fn accept(&mut self) -> Step {
        if self.state.is_grep() {
            self.accept_grep()
        } else {
            self.accept_file()
        }
    }

    fn accept_file(&mut self) -> Step {
        let Some(state) = self.state.files() else {
            return Step::Continue;
        };
        let Some(path) = state.accept_target() else {
            self.ensure_wait();
            return Step::Continue;
        };
        if let Some(error) = self.stop_job() {
            return self.action_failed(STOP_FAILED_PREFIX, &error);
        }
        let buffer = match editor_buffers_write::open(&path) {
            Ok(buffer) => buffer,
            Err(error) => return self.action_failed(OPEN_FAILED_PREFIX, &error),
        };
        if let Err(step) = self.focus_buffer_window(buffer.buffer) {
            return step;
        }
        self.finish_accept()
    }

    fn accept_grep(&mut self) -> Step {
        let Some(state) = self.state.grep() else {
            return Step::Continue;
        };
        let Some(target) = state.accept_target() else {
            self.ensure_wait();
            return Step::Continue;
        };
        if let Some(error) = self.stop_job() {
            return self.action_failed(SEARCH_STOP_FAILED_PREFIX, &error);
        }
        let buffer = match editor_buffers_write::open(&target::open_path(&target.path)) {
            Ok(buffer) => buffer,
            Err(error) => return self.action_failed(OPEN_FAILED_PREFIX, &error),
        };
        let position = match validate_match(buffer.buffer, &target) {
            MatchCheck::Valid(position) => position,
            MatchCheck::Missing => {
                return self.match_notice(MISSING_MATCH_PREFIX, MISSING_MATCH_DETAIL);
            }
            MatchCheck::Changed => {
                return self.match_notice(CHANGED_MATCH_PREFIX, CHANGED_MATCH_DETAIL);
            }
            MatchCheck::ReadFailed(error) => {
                return self.action_failed(LINE_READ_FAILED_PREFIX, &error);
            }
        };
        if let Err(step) = self.focus_buffer_window(buffer.buffer) {
            return step;
        }
        if let Err(error) = editor_control::set_cursor(buffer.buffer, position) {
            return self.action_failed(CURSOR_FAILED_PREFIX, &error);
        }
        self.finish_accept()
    }

    fn match_notice(&mut self, prefix: &str, detail: &str) -> Step {
        let paint = self
            .state
            .grep_mut()
            .map(|state| state.action_notice(prefix, detail));
        self.after_paint(paint)
    }

    fn focus_buffer_window(&mut self, buffer: u64) -> Result<(), Step> {
        let windows = match editor_windows::list_windows() {
            Ok(windows) => windows,
            Err(error) => {
                return Err(self.action_failed(WINDOW_LOOKUP_FAILED_PREFIX, &error));
            }
        };
        match find_window(&windows, buffer) {
            WindowTarget::Active => Ok(()),
            WindowTarget::Inactive(window) => match editor_windows::focus(window) {
                Ok(_) => Ok(()),
                Err(error) => Err(self.action_failed(FOCUS_FAILED_PREFIX, &error)),
            },
            WindowTarget::Missing => {
                let paint = if let Some(state) = self.state.files_mut() {
                    Some(state.action_notice(OPEN_FAILED_PREFIX, NO_WINDOW_MESSAGE))
                } else {
                    self.state
                        .grep_mut()
                        .map(|state| state.action_notice(OPEN_FAILED_PREFIX, NO_WINDOW_MESSAGE))
                };
                Err(self.after_paint(paint))
            }
        }
    }

    fn finish_accept(&mut self) -> Step {
        Step::Finished(self.cleanup())
    }
}

enum MatchCheck {
    Valid(Position),
    Missing,
    Changed,
    ReadFailed(Error),
}

fn validate_match(buffer: u64, target: &AcceptedMatch) -> MatchCheck {
    let Some(start_line) = target.line.checked_sub(1) else {
        return MatchCheck::Changed;
    };
    let range = match editor_buffers::get_lines(buffer, start_line, 1) {
        Ok(range) => range,
        Err(error) => return MatchCheck::ReadFailed(error),
    };
    let Some(current) = range.lines.first() else {
        return MatchCheck::Missing;
    };
    let Some(byte_column) = target.column.checked_sub(1) else {
        return MatchCheck::Changed;
    };
    let column = byte_column as usize;
    let valid =
        current == &target.text && column <= current.len() && current.is_char_boundary(column);
    if valid {
        MatchCheck::Valid(Position {
            line: start_line,
            byte_column,
        })
    } else {
        MatchCheck::Changed
    }
}

enum WindowTarget {
    Active,
    Inactive(u64),
    Missing,
}

fn find_window(windows: &[WindowInfo], buffer: u64) -> WindowTarget {
    let mut inactive = None;
    for window in windows.iter().filter(|window| window.buffer == buffer) {
        if window.active {
            return WindowTarget::Active;
        }
        if inactive.is_none() {
            inactive = Some(window.window);
        }
    }
    match inactive {
        Some(window) => WindowTarget::Inactive(window),
        None => WindowTarget::Missing,
    }
}
