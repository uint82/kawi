//! Display-safe text for the overlay and terminal notices.
//!
//! Filenames can contain terminal escapes, line breaks, and bidi controls.
//! Rows escape those bytes instead of deleting them, so two different raw
//! paths never display the same way. The raw path stays untouched for opening.
//! Limits are byte-based because the host overlay counts UTF-8 bytes.

mod escape;
mod grep;
mod viewport;

use escape::{clip_in_place, escape_tail, escape_text};

pub use grep::{grep_row, grep_title, GREP_TITLE_PREFIX, MAX_GREP_PATH_BYTES, MAX_GREP_ROW_BYTES};

pub use viewport::{page_size, Viewport, BORDER_ROWS};

pub const TITLE_PREFIX: &str = "Find Files: ";
pub const MAX_TITLE_BYTES: usize = 256;
pub const MAX_STATUS_BYTES: usize = 256;
pub const MAX_DISPLAY_PATH_BYTES: usize = 1000;
pub const MAX_ROWS: usize = 1000;
pub const CLIP_MARKER: &str = "...";
pub const TRUNCATION_WARNING: &str = "truncated";
pub const QUERY_LIMIT_NOTICE: &str = "query limit reached";

/// Which phase produced the current rows. The plugin never uses a style to
/// imply this state; the label in the status line is the source of truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListState {
    Idle,
    Loading,
    Partial,
    Complete,
    Incomplete,
}

impl ListState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Loading => "loading",
            Self::Partial => "partial",
            Self::Complete => "complete",
            Self::Incomplete => "incomplete",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusInfo<'a> {
    pub matches: usize,
    pub shown: usize,
    pub selected: Option<usize>,
    pub state: ListState,
    pub truncated: bool,
    pub notice: Option<&'a str>,
}

/// Render one path without terminal controls, escaping `\` as `\\` so an
/// escape like `\x1B` cannot be confused with the literal filename `\x1B`.
/// Clipped output ends with an ASCII marker on a UTF-8 boundary.
pub fn escape_path(path: &str) -> String {
    escape_text(path, Some(MAX_DISPLAY_PATH_BYTES), CLIP_MARKER)
}

/// Overlay title with as much of the query's escaped tail as fits. Keeping
/// the tail shows what was typed while a long query overflows the title.
pub fn title(query: &str) -> String {
    title_with(TITLE_PREFIX, query)
}

pub(super) fn title_with(prefix: &str, query: &str) -> String {
    let available = MAX_TITLE_BYTES - prefix.len();
    let mut title = String::with_capacity(MAX_TITLE_BYTES);
    title.push_str(prefix);
    title.push_str(&escape_tail(query, available));
    title
}

/// Counts, position, phase, and an optional notice. The position is clamped
/// to shown rows so a shrinking result set never shows `3/2`.
pub fn status(info: &StatusInfo<'_>) -> String {
    status_with_marks(info, 0)
}

/// Status line with the mark count inserted before any notice.
pub fn status_with_marks(info: &StatusInfo<'_>, marked: usize) -> String {
    let position = match (info.shown, info.selected) {
        (0, _) | (_, None) => 0,
        (shown, Some(index)) => index.saturating_add(1).min(shown),
    };
    let mut text = format!(
        "{} matches | {}/{} | {}",
        info.matches,
        position,
        info.shown,
        info.state.label()
    );
    if info.truncated {
        text.push_str(" | ");
        text.push_str(TRUNCATION_WARNING);
    }
    if marked > 0 {
        text.push_str(" | ");
        text.push_str(&format!("{marked} marked"));
    }
    if let Some(notice) = info.notice {
        if !notice.is_empty() {
            let separator = " | ";
            let used = text.len().saturating_add(separator.len());
            let remaining = MAX_STATUS_BYTES.saturating_sub(used);
            if remaining > CLIP_MARKER.len() {
                let escaped = escape_text(notice, Some(remaining), CLIP_MARKER);
                text.push_str(separator);
                text.push_str(&escaped);
            }
        }
    }
    clip_in_place(&mut text, MAX_STATUS_BYTES, CLIP_MARKER);
    text
}

pub fn row(path: &str) -> String {
    escape_path(path)
}

/// Join a trusted static prefix with bounded detail. `status` escapes the
/// combined notice, so callers can pass raw error text without double escaping.
pub fn notice(prefix: &str, detail: &str) -> String {
    let mut output = String::new();
    for character in prefix.chars() {
        if output.len() + character.len_utf8() > MAX_STATUS_BYTES {
            return output;
        }
        output.push(character);
    }
    for character in detail.chars() {
        if output.len() + CLIP_MARKER.len() + character.len_utf8() > MAX_STATUS_BYTES {
            output.push_str(CLIP_MARKER);
            break;
        }
        output.push(character);
    }
    output
}

/// Safe text for `ui.message`, where the host does not run overlay escaping.
pub fn message(text: &str) -> String {
    escape_text(text, Some(MAX_STATUS_BYTES), CLIP_MARKER)
}

pub fn rows<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    paths.into_iter().take(MAX_ROWS).map(row).collect()
}

#[cfg(test)]
mod tests;
