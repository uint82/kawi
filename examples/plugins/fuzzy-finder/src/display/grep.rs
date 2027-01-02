use super::{escape_text, title_with, CLIP_MARKER};

pub const GREP_TITLE_PREFIX: &str = "Grep: ";
pub const MAX_GREP_ROW_BYTES: usize = 1000;
pub const MAX_GREP_PATH_BYTES: usize = 400;

pub fn grep_title(query: &str) -> String {
    title_with(GREP_TITLE_PREFIX, query)
}

pub fn grep_row(path: &str, line: u32, column: u32, text: &str) -> String {
    let mut row = escape_text(path, Some(MAX_GREP_PATH_BYTES), CLIP_MARKER);
    row.push(':');
    row.push_str(&line.to_string());
    row.push(':');
    row.push_str(&column.to_string());
    row.push(':');
    let remaining = MAX_GREP_ROW_BYTES.saturating_sub(row.len());
    row.push_str(&escape_text(text, Some(remaining), CLIP_MARKER));
    row
}
