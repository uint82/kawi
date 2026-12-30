use std::collections::BTreeMap;

use crate::diff::Hunk;
use crate::limits::MAX_SIGN_COUNT;

pub const GROUP_ADDED: &str = "added";
pub const GROUP_CHANGED: &str = "changed";
pub const GROUP_DELETED: &str = "deleted";
pub const GROUP_UNTRACKED: &str = "untracked";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignKind {
    Added,
    Changed,
    ChangedDeleted,
    Deleted,
    TopDeleted,
    Untracked,
}

impl SignKind {
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Added | Self::Changed => "┃",
            Self::ChangedDeleted => "~",
            Self::Deleted => "▔",
            Self::TopDeleted => "▁",
            Self::Untracked => "┆",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            Self::Added => GROUP_ADDED,
            Self::Untracked => GROUP_UNTRACKED,
            Self::Changed | Self::ChangedDeleted => GROUP_CHANGED,
            Self::Deleted | Self::TopDeleted => GROUP_DELETED,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedSign {
    pub line: usize,
    pub kind: SignKind,
}

pub fn map_hunks(hunks: &[Hunk], buffer_len: usize) -> Result<Vec<MappedSign>, SignFailure> {
    let mut rows = BTreeMap::new();
    if buffer_len == 0 {
        return Ok(Vec::new());
    }
    for hunk in hunks {
        map_hunk(hunk, buffer_len, &mut rows);
    }
    finish(rows)
}

pub fn untracked(buffer_len: usize) -> Result<Vec<MappedSign>, SignFailure> {
    if buffer_len > MAX_SIGN_COUNT {
        return Err(SignFailure::TooManySigns);
    }
    Ok((0..buffer_len)
        .map(|line| MappedSign {
            line,
            kind: SignKind::Untracked,
        })
        .collect())
}

fn map_hunk(hunk: &Hunk, len: usize, rows: &mut BTreeMap<usize, SignKind>) {
    match (hunk.added, hunk.removed) {
        (added, 0) => mark_range(rows, hunk.start, added, SignKind::Added, len),
        (0, _) => mark_deletion(rows, hunk.start, len),
        (added, removed) => mark_change(rows, hunk.start, added, removed, len),
    }
}

fn mark_deletion(rows: &mut BTreeMap<usize, SignKind>, start: usize, len: usize) {
    if start == 0 {
        rows.insert(0, SignKind::TopDeleted);
    } else if start <= len {
        rows.insert(start - 1, SignKind::Deleted);
    }
}

fn mark_change(
    rows: &mut BTreeMap<usize, SignKind>,
    start: usize,
    added: usize,
    removed: usize,
    len: usize,
) {
    let common = added.min(removed);
    mark_range(rows, start, common, SignKind::Changed, len);
    if removed > added && common > 0 {
        let last = start + common - 1;
        if last < len {
            rows.insert(last, SignKind::ChangedDeleted);
        }
    }
    if added > common {
        mark_range(rows, start + common, added - common, SignKind::Added, len);
    }
}

fn mark_range(
    rows: &mut BTreeMap<usize, SignKind>,
    start: usize,
    count: usize,
    kind: SignKind,
    len: usize,
) {
    for line in start..start.saturating_add(count) {
        if line < len {
            rows.insert(line, kind);
        }
    }
}

fn finish(rows: BTreeMap<usize, SignKind>) -> Result<Vec<MappedSign>, SignFailure> {
    if rows.len() > MAX_SIGN_COUNT {
        return Err(SignFailure::TooManySigns);
    }
    Ok(rows
        .into_iter()
        .map(|(line, kind)| MappedSign { line, kind })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignFailure {
    TooManySigns,
}

#[cfg(test)]
#[path = "signs_tests.rs"]
mod tests;
