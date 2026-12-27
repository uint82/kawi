//! Display-safe text for the overlay and terminal notices.
//!
//! Filenames can contain terminal escapes, line breaks, and bidi controls.
//! Rows escape those bytes instead of deleting them, so two different raw
//! paths never display the same way. The raw path stays untouched for opening.
//! Limits are byte-based because the host overlay counts UTF-8 bytes.

mod viewport;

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
    Loading,
    Partial,
    Complete,
    Incomplete,
}

impl ListState {
    pub fn label(self) -> &'static str {
        match self {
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
    let available = MAX_TITLE_BYTES - TITLE_PREFIX.len();
    let mut title = String::with_capacity(MAX_TITLE_BYTES);
    title.push_str(TITLE_PREFIX);
    title.push_str(&escape_tail(query, available));
    title
}

/// Counts, position, phase, and an optional notice. The position is clamped
/// to shown rows so a shrinking result set never shows `3/2`.
pub fn status(info: &StatusInfo<'_>) -> String {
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

// Walk backwards in whole escaped pieces: clipping half an escape sequence
// would display a different path than the real one.
fn escape_tail(text: &str, max: usize) -> String {
    let mut used = 0usize;
    let mut start = text.len();
    for (index, character) in text.char_indices().rev() {
        let len = escape_piece(character).len();
        if len > max.saturating_sub(used) {
            break;
        }
        used += len;
        start = index;
    }
    let mut output = String::with_capacity(used);
    for character in text[start..].chars() {
        escape_piece(character).push_to(&mut output);
    }
    output
}

fn escape_text(text: &str, limit: Option<usize>, marker: &str) -> String {
    let max = match limit {
        Some(limit) => limit,
        None => usize::MAX,
    };
    if max == 0 {
        return String::new();
    }
    let mut output = String::new();
    let mut clipped = false;
    for character in text.chars() {
        let piece = escape_piece(character);
        if output.len().saturating_add(piece.len()) > max {
            clipped = true;
            break;
        }
        piece.push_to(&mut output);
    }
    if clipped {
        let marker = fit_marker(marker, max);
        let prefix_limit = max - marker.len();
        clip_in_place(&mut output, prefix_limit, "");
        output.push_str(marker);
    }
    output
}

fn fit_marker(marker: &str, limit: usize) -> &str {
    let mut end = marker.len().min(limit);
    while end > 0 && !marker.is_char_boundary(end) {
        end -= 1;
    }
    &marker[..end]
}

fn clip_in_place(text: &mut String, limit: usize, marker: &str) {
    if text.len() <= limit {
        return;
    }
    let marker = fit_marker(marker, limit);
    let prefix_limit = limit - marker.len();
    let mut end = prefix_limit.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push_str(marker);
}

// Escapes are short ASCII sequences. Fixed buffers avoid one allocation per
// character while scanning a path; String only grows for normal characters.
enum Piece {
    Character(char),
    Ascii { bytes: [u8; 10], len: usize },
}

impl Piece {
    fn len(&self) -> usize {
        match self {
            Self::Character(character) => character.len_utf8(),
            Self::Ascii { len, .. } => *len,
        }
    }

    fn push_to(&self, output: &mut String) {
        match self {
            Self::Character(character) => output.push(*character),
            Self::Ascii { bytes, len } => {
                for &byte in &bytes[..*len] {
                    output.push(char::from(byte));
                }
            }
        }
    }
}

fn escape_piece(character: char) -> Piece {
    if character == '\\' {
        let mut bytes = [0; 10];
        bytes[0] = b'\\';
        bytes[1] = b'\\';
        return Piece::Ascii { bytes, len: 2 };
    }
    if character.is_control() {
        let code = character as u32;
        if code <= 0xFF {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            let mut bytes = [0; 10];
            bytes[0] = b'\\';
            bytes[1] = b'x';
            bytes[2] = HEX[((code >> 4) & 0xF) as usize];
            bytes[3] = HEX[(code & 0xF) as usize];
            return Piece::Ascii { bytes, len: 4 };
        }
        return unicode_escape(character);
    }
    if is_line_separator(character) || is_bidi_control(character) {
        return unicode_escape(character);
    }
    Piece::Character(character)
}

fn unicode_escape(character: char) -> Piece {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let code = character as u32;
    let width = match code {
        0..=0xFFFF => 4,
        0x10000..=0xFFFFF => 5,
        _ => 6,
    };
    let mut bytes = [0; 10];
    bytes[0] = b'\\';
    bytes[1] = b'u';
    bytes[2] = b'{';
    for index in 0..width {
        let shift = 4 * (width - 1 - index);
        bytes[3 + index] = HEX[((code >> shift) & 0xF) as usize];
    }
    bytes[3 + width] = b'}';
    Piece::Ascii {
        bytes,
        len: 4 + width,
    }
}

fn is_line_separator(character: char) -> bool {
    matches!(character, '\u{2028}' | '\u{2029}')
}

fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
mod tests;
