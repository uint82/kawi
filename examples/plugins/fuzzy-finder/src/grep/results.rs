use crate::candidates::{MAX_ARENA_BYTES, MAX_CANDIDATES};

use super::parser::{GrepRecord, MAX_MATCH_TEXT_BYTES, MAX_PATH_BYTES};

pub const MAX_RESULTS: usize = MAX_CANDIDATES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    len: usize,
}

#[derive(Debug)]
struct Stored {
    path: Span,
    text: Span,
    line: u32,
    column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrepMatch<'a> {
    pub path: &'a str,
    pub line: u32,
    pub column: u32,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedMatch {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct GrepResults {
    arena: String,
    rows: Vec<Stored>,
    count_overflow: bool,
    arena_overflow: bool,
}

impl GrepResults {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<GrepMatch<'_>> {
        let row = self.rows.get(index)?;
        Some(GrepMatch {
            path: self
                .arena
                .get(row.path.start..row.path.start + row.path.len)?,
            line: row.line,
            column: row.column,
            text: self
                .arena
                .get(row.text.start..row.text.start + row.text.len)?,
        })
    }

    pub fn push(&mut self, record: GrepRecord) -> bool {
        if self.rows.len() >= MAX_RESULTS {
            self.count_overflow = true;
            return false;
        }
        if record.path.len() > MAX_PATH_BYTES
            || record.text.len() > MAX_MATCH_TEXT_BYTES
            || self.arena.len() + record.path.len() + record.text.len() > MAX_ARENA_BYTES
        {
            self.arena_overflow = true;
            return false;
        }
        let path_start = self.arena.len();
        self.arena.push_str(&record.path);
        let text_start = self.arena.len();
        self.arena.push_str(&record.text);
        self.rows.push(Stored {
            path: Span {
                start: path_start,
                len: record.path.len(),
            },
            text: Span {
                start: text_start,
                len: record.text.len(),
            },
            line: record.line,
            column: record.column,
        });
        true
    }

    pub fn accept(&self, index: usize) -> Option<AcceptedMatch> {
        let row = self.get(index)?;
        Some(AcceptedMatch {
            path: row.path.to_string(),
            line: row.line,
            column: row.column,
            text: row.text.to_string(),
        })
    }

    pub fn is_truncated(&self) -> bool {
        self.count_overflow || self.arena_overflow
    }

    pub fn arena_len(&self) -> usize {
        self.arena.len()
    }

    pub fn count_overflowed(&self) -> bool {
        self.count_overflow
    }

    pub fn arena_overflowed(&self) -> bool {
        self.arena_overflow
    }
}

#[cfg(test)]
mod tests;
