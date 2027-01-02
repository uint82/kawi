//! Turn accepted grep rows into revision-safe line edits.
//!
//! Grep may report the same file or line more than once. Duplicate columns
//! collapse into one edit, conflicting line text rejects the line, and all
//! edits for a file are returned together so the host can apply one undoable
//! batch.

use kawi_plugin_sdk::types::{Edit, Position};

use crate::grep::AcceptedMatch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceScope {
    Selected,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineTarget {
    pub line: u32,
    pub text: String,
    pub columns: Vec<u32>,
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTarget {
    pub path: String,
    pub lines: Vec<LineTarget>,
}

/// Group matches by file and line in a deterministic order for edit batches.
pub fn group_targets(targets: Vec<AcceptedMatch>) -> Vec<FileTarget> {
    let mut files: Vec<FileTarget> = Vec::new();
    for target in targets {
        let file_index = match files.iter().position(|file| file.path == target.path) {
            Some(index) => index,
            None => {
                files.push(FileTarget {
                    path: target.path.clone(),
                    lines: Vec::new(),
                });
                files.len() - 1
            }
        };
        add_line_target(&mut files[file_index], &target);
    }
    for file in &mut files {
        file.lines.sort_by_key(|line| line.line);
        for line in &mut file.lines {
            line.columns.sort_unstable();
        }
    }
    files
}

fn add_line_target(file: &mut FileTarget, target: &AcceptedMatch) {
    let Some(line) = file.lines.iter_mut().find(|line| line.line == target.line) else {
        file.lines.push(LineTarget {
            line: target.line,
            text: target.text.clone(),
            columns: vec![target.column],
            conflict: false,
        });
        return;
    };
    // Two rows disagreeing about the line text means neither row is trustworthy.
    line.conflict |= line.text != target.text;
    if !line.columns.contains(&target.column) {
        line.columns.push(target.column);
    }
}

/// Build byte-positioned replacements for one re-read line.
///
/// Rejects the target unless the line still matches the grep snapshot and
/// every reported column starts the literal query. An empty query is rejected
/// because `match_indices` would otherwise match at every char boundary.
pub fn build_line_edits(
    target: &LineTarget,
    current: &str,
    query: &str,
    replacement: &str,
    scope: ReplaceScope,
) -> Result<Vec<Edit>, &'static str> {
    validate_target(target, current, query)?;
    let spans = match_spans(target, current, query, scope)?;
    let line = target.line.checked_sub(1).ok_or("match changed")?;
    spans
        .into_iter()
        .map(|(start, end)| replacement_edit(line, start, end, replacement))
        .collect()
}

fn validate_target(target: &LineTarget, current: &str, query: &str) -> Result<(), &'static str> {
    if target.conflict || current != target.text || query.is_empty() || target.columns.is_empty() {
        return Err("match changed");
    }
    Ok(())
}

fn replacement_edit(
    line: u32,
    start: usize,
    end: usize,
    replacement: &str,
) -> Result<Edit, &'static str> {
    let start = u32::try_from(start).map_err(|_| "match changed")?;
    let end = u32::try_from(end).map_err(|_| "match changed")?;
    Ok(Edit {
        start: Position {
            line,
            byte_column: start,
        },
        end: Position {
            line,
            byte_column: end,
        },
        text: replacement.to_string(),
    })
}

fn match_spans(
    target: &LineTarget,
    current: &str,
    query: &str,
    scope: ReplaceScope,
) -> Result<Vec<(usize, usize)>, &'static str> {
    match scope {
        ReplaceScope::All => {
            for column in &target.columns {
                match_start(current, *column, query)?;
            }
            // rg reports non-overlapping literal matches, the same scan
            // `match_indices` performs left to right.
            Ok(current
                .match_indices(query)
                .map(|(start, matched)| (start, start + matched.len()))
                .collect())
        }
        ReplaceScope::Selected => {
            let mut spans = Vec::with_capacity(target.columns.len());
            for column in &target.columns {
                let start = match_start(current, *column, query)?;
                spans.push((start, start + query.len()));
            }
            // Mark order is arbitrary. Sorting keeps host edits ordered and
            // makes overlap detection a single adjacent-pair check.
            spans.sort_unstable_by_key(|span| span.0);
            if spans.windows(2).any(|pair| pair[1].0 < pair[0].1) {
                return Err("overlapping matches");
            }
            Ok(spans)
        }
    }
}

fn match_start(current: &str, column: u32, query: &str) -> Result<usize, &'static str> {
    let start = column.checked_sub(1).ok_or("match changed")?;
    let start = usize::try_from(start).map_err(|_| "match changed")?;
    if !current.is_char_boundary(start) {
        return Err("match changed");
    }
    let tail = current.get(start..).ok_or("match changed")?;
    if !tail.starts_with(query) {
        return Err("match changed");
    }
    Ok(start)
}

#[cfg(test)]
mod tests;
