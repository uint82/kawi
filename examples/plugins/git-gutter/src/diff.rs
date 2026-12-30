use std::time::{Duration, Instant};

use similar::{Algorithm, DiffOp, TextDiff};

use crate::limits::{MAX_DIFF_TIME_MS, MAX_LINE_COUNT, MAX_TEXT_BYTES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub start: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFailure {
    TooLarge,
    Binary,
    InvalidEncoding,
    TooManyLines,
    DiffTimeout,
}

pub fn split_blob_lines(text: &str) -> Result<Vec<&str>, TextFailure> {
    validate_text(text, true)?;
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    ensure_line_count(lines.len())?;
    Ok(lines)
}

pub fn split_buffer_lines(text: &str) -> Result<Vec<&str>, TextFailure> {
    validate_text(text, false)?;
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let pieces: Vec<&str> = text.split('\n').collect();
    let total = pieces.len();
    let count = total - usize::from(text.ends_with('\n'));
    let mut lines = Vec::with_capacity(count);
    for (index, line) in pieces.into_iter().take(count).enumerate() {
        let has_newline = index + 1 < total;
        lines.push(match line.strip_suffix('\r') {
            Some(trimmed) if has_newline => trimmed,
            _ => line,
        });
    }
    if lines.len() == 1 && lines[0].is_empty() {
        lines.clear();
    }
    ensure_line_count(lines.len())?;
    Ok(lines)
}

pub fn diff_lines(baseline: &[&str], buffer: &[&str]) -> Result<Vec<Hunk>, TextFailure> {
    diff_lines_with_timeout(baseline, buffer, Duration::from_millis(MAX_DIFF_TIME_MS))
}

fn diff_lines_with_timeout(
    baseline: &[&str],
    buffer: &[&str],
    timeout: Duration,
) -> Result<Vec<Hunk>, TextFailure> {
    if baseline == buffer {
        return Ok(Vec::new());
    }
    if baseline.len() > MAX_LINE_COUNT || buffer.len() > MAX_LINE_COUNT {
        return Err(TextFailure::TooManyLines);
    }
    let started = Instant::now();
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(timeout)
        .diff_slices(baseline, buffer);
    if started.elapsed() >= timeout {
        return Err(TextFailure::DiffTimeout);
    }
    Ok(group_hunks(diff.ops()))
}

fn group_hunks(ops: &[DiffOp]) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    let mut current: Option<Hunk> = None;
    for op in ops {
        let (start, added, removed) = match *op {
            DiffOp::Equal { .. } => {
                if let Some(hunk) = current.take() {
                    hunks.push(hunk);
                }
                continue;
            }
            DiffOp::Delete {
                old_len, new_index, ..
            } => (new_index, 0, old_len),
            DiffOp::Insert {
                new_index, new_len, ..
            } => (new_index, new_len, 0),
            DiffOp::Replace {
                old_len,
                new_index,
                new_len,
                ..
            } => (new_index, new_len, old_len),
        };
        if let Some(hunk) = current.as_mut() {
            hunk.start = hunk.start.min(start);
            hunk.added += added;
            hunk.removed += removed;
        } else {
            current = Some(Hunk {
                start,
                added,
                removed,
            });
        }
    }
    if let Some(hunk) = current {
        hunks.push(hunk);
    }
    hunks
}

fn validate_text(text: &str, reject_replacement: bool) -> Result<(), TextFailure> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(TextFailure::TooLarge);
    }
    if text.contains('\0') {
        return Err(TextFailure::Binary);
    }
    if reject_replacement && text.contains('\u{fffd}') {
        return Err(TextFailure::InvalidEncoding);
    }
    Ok(())
}

fn ensure_line_count(count: usize) -> Result<(), TextFailure> {
    if count > MAX_LINE_COUNT {
        Err(TextFailure::TooManyLines)
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
