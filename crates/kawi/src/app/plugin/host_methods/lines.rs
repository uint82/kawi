use kawi_buffer::logical_line_count;
use kawi_plugin::{LineRange, RpcError, MAX_LINE_RANGE_LINES};
use ropey::{Rope, RopeSlice};

use super::util::ensure_response_text_fits;

// Two quotes and a comma for each string in the serialized lines array.
const LINE_JSON_OVERHEAD: usize = 3;

pub(super) fn line_range(
    snapshot: &Rope,
    buffer: u64,
    revision: u64,
    start_line: u32,
    line_count: u32,
) -> Result<LineRange, RpcError> {
    let start = usize::try_from(start_line)
        .map_err(|_| RpcError::invalid_params("start line is too large"))?;
    let count = validate_line_count(line_count)?;
    let available = logical_line_count(snapshot)
        .saturating_sub(start)
        .min(count);
    let mut lines = Vec::with_capacity(available);
    let mut bytes = 0usize;
    for row in start..start.saturating_add(available) {
        let line = line_content(snapshot, row);
        bytes = bytes
            .saturating_add(line.len_bytes())
            .saturating_add(LINE_JSON_OVERHEAD);
        ensure_response_text_fits(bytes)?;
        lines.push(line.to_string());
    }
    Ok(LineRange {
        buffer,
        revision,
        start_line,
        lines,
    })
}

fn validate_line_count(line_count: u32) -> Result<usize, RpcError> {
    let count = usize::try_from(line_count)
        .map_err(|_| RpcError::invalid_params("line count is too large"))?;
    if count > MAX_LINE_RANGE_LINES {
        return Err(RpcError::invalid_params(format!(
            "line count exceeds maximum of {MAX_LINE_RANGE_LINES}"
        )));
    }
    Ok(count)
}

fn line_content(rope: &Rope, row: usize) -> RopeSlice<'_> {
    // An empty buffer still has one logical line, but Ropey has no line slice to lend.
    if rope.len_chars() == 0 {
        return rope.slice(0..0);
    }
    trim_ending(rope.line(row))
}

fn trim_ending(mut line: RopeSlice<'_>) -> RopeSlice<'_> {
    if line.len_chars() > 0 && line.char(line.len_chars() - 1) == '\n' {
        line = line.slice(..line.len_chars() - 1);
    }
    if line.len_chars() > 0 && line.char(line.len_chars() - 1) == '\r' {
        line = line.slice(..line.len_chars() - 1);
    }
    line
}
