use std::time::Duration;

use kawi_plugin_sdk::types::{Edit, Position};
use similar::{Algorithm, DiffOp, TextDiff};

const MAX_DIFF_TIME_MS: u64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hunk {
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
}

pub fn edits(old: &str, new: &str) -> Vec<Edit> {
    edits_with_timeout(old, new, Duration::from_millis(MAX_DIFF_TIME_MS))
}

pub(crate) fn edits_with_timeout(old: &str, new: &str, timeout: Duration) -> Vec<Edit> {
    if old == new {
        return Vec::new();
    }
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(timeout)
        .diff_slices(&old_lines, &new_lines);
    collect_hunks(diff.ops())
        .into_iter()
        .map(|hunk| to_edit(&old_lines, &new_lines, hunk))
        .collect()
}

fn split_lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn collect_hunks(ops: &[DiffOp]) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut current: Option<Hunk> = None;
    for op in ops {
        if matches!(op, DiffOp::Equal { .. }) {
            if let Some(hunk) = current.take() {
                hunks.push(hunk);
            }
            continue;
        }
        let old = op.old_range();
        let new = op.new_range();
        match current.as_mut() {
            Some(hunk) => {
                hunk.old_end = old.end;
                hunk.new_end = new.end;
            }
            None => {
                current = Some(Hunk {
                    old_start: old.start,
                    old_end: old.end,
                    new_start: new.start,
                    new_end: new.end,
                });
            }
        }
    }
    if let Some(hunk) = current {
        hunks.push(hunk);
    }
    hunks
}

fn to_edit(old_lines: &[&str], new_lines: &[&str], hunk: Hunk) -> Edit {
    Edit {
        start: boundary(old_lines, hunk.old_start),
        end: boundary(old_lines, hunk.old_end),
        text: new_lines[hunk.new_start..hunk.new_end].concat(),
    }
}

fn boundary(lines: &[&str], index: usize) -> Position {
    if index < lines.len() {
        return position(index as u32, 0);
    }
    match lines.last() {
        Some(last) if last.ends_with('\n') => position(lines.len() as u32, 0),
        Some(last) => position((lines.len() - 1) as u32, last.len() as u32),
        None => position(0, 0),
    }
}

fn position(line: u32, byte_column: u32) -> Position {
    Position { line, byte_column }
}
