use kawi_buffer::logical_line_count;
use kawi_plugin::{LineRange, RpcError, MAX_LINE_RANGE_LINES};
use ropey::Rope;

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
    let lines = collect_lines(snapshot, start, available)?;
    Ok(LineRange {
        buffer,
        revision,
        start_line,
        lines,
    })
}

fn collect_lines(snapshot: &Rope, start: usize, available: usize) -> Result<Vec<String>, RpcError> {
    if available == 0 {
        return Ok(Vec::new());
    }
    let start_char = snapshot.line_to_char(start);
    let end_line = start.saturating_add(available).min(snapshot.len_lines());
    let text = snapshot
        .slice(start_char..snapshot.line_to_char(end_line))
        .to_string();
    let mut lines = Vec::with_capacity(available);
    let mut bytes = 0usize;
    for line in text.split('\n').take(available) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        bytes = bytes
            .saturating_add(line.len())
            .saturating_add(LINE_JSON_OVERHEAD);
        ensure_response_text_fits(bytes)?;
        lines.push(line.to_string());
    }
    Ok(lines)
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
