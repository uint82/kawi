use serde_json::{json, Value};

use kawi_plugin::RpcError;

const FIRST_OPENED_BUFFER_ID: u64 = 2;

#[derive(Debug)]
struct ScriptBuffer {
    id: u64,
    path: String,
    revision: u64,
    lines: Vec<String>,
}

struct ParsedEdit {
    line: usize,
    start: usize,
    end: usize,
    text: String,
}

pub(super) struct Buffers {
    last_buffer: u64,
    last_path: Value,
    lines: Vec<String>,
    entries: Vec<ScriptBuffer>,
    fail_apply_path: Option<String>,
}

impl Buffers {
    #[cfg(feature = "wasm")]
    pub(super) fn new(initial_buffer: u64) -> Self {
        Self {
            last_buffer: initial_buffer,
            last_path: Value::Null,
            lines: Vec::new(),
            entries: Vec::new(),
            fail_apply_path: None,
        }
    }

    pub(super) fn set_lines(&mut self, lines: Vec<String>) {
        self.lines = lines;
    }

    pub(super) fn set_fail_apply_path(&mut self, path: &str) {
        self.fail_apply_path = Some(path.to_string());
    }

    pub(super) fn last_buffer(&self) -> u64 {
        self.last_buffer
    }

    pub(super) fn last_path(&self) -> Value {
        self.last_path.clone()
    }

    pub(super) fn open(&mut self, params: &Value) -> Result<Value, RpcError> {
        let path = params["path"].as_str().unwrap_or_default();
        let (buffer, revision) = match self.entries.iter().find(|entry| entry.path == path) {
            Some(entry) => (entry.id, entry.revision),
            None => {
                let id = FIRST_OPENED_BUFFER_ID + self.entries.len() as u64;
                self.entries.push(ScriptBuffer {
                    id,
                    path: path.to_string(),
                    revision: 1,
                    lines: self.lines.clone(),
                });
                (id, 1)
            }
        };
        self.last_buffer = buffer;
        self.last_path = params["path"].clone();
        Ok(json!({
            "buffer": buffer,
            "revision": revision,
            "path": params["path"],
            "language": null,
            "modified": false,
            "text": null,
        }))
    }

    pub(super) fn get_lines(&self, params: &Value) -> Result<Value, RpcError> {
        let buffer = params["buffer"].as_u64().unwrap_or(self.last_buffer);
        let (revision, lines) = match self.entries.iter().find(|entry| entry.id == buffer) {
            Some(entry) => (entry.revision, entry.lines.as_slice()),
            None => (1, self.lines.as_slice()),
        };
        let start = params["start_line"].as_u64().unwrap_or(0) as usize;
        let count = params["line_count"].as_u64().unwrap_or(0) as usize;
        let lines = lines
            .iter()
            .skip(start)
            .take(count)
            .cloned()
            .collect::<Vec<_>>();
        Ok(json!({
            "buffer": buffer,
            "revision": revision,
            "start_line": start,
            "lines": lines,
        }))
    }

    pub(super) fn apply_edit(&mut self, params: &Value) -> Result<Value, RpcError> {
        let buffer = params["buffer"].as_u64().unwrap_or_default();
        let revision = params["revision"].as_u64().unwrap_or_default();
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == buffer) else {
            return Err(RpcError::buffer_not_found(buffer));
        };
        if self.fail_apply_path.as_deref() == Some(entry.path.as_str()) {
            return Err(RpcError::stale_revision(revision, entry.revision + 1));
        }
        if revision != entry.revision {
            return Err(RpcError::stale_revision(revision, entry.revision));
        }
        let edits = params["edits"].as_array().cloned().unwrap_or_default();
        apply_edits(&mut entry.lines, &edits)?;
        entry.revision += 1;
        Ok(json!({ "revision": entry.revision }))
    }
}

fn apply_edits(lines: &mut [String], edits: &[Value]) -> Result<(), RpcError> {
    let mut parsed = edits
        .iter()
        .map(parse_edit)
        .collect::<Result<Vec<_>, _>>()?;
    parsed.sort_by_key(|edit| (edit.line, edit.start));
    validate_edits(lines, &parsed)?;
    for edit in parsed.iter().rev() {
        lines[edit.line].replace_range(edit.start..edit.end, &edit.text);
    }
    Ok(())
}

fn parse_edit(edit: &Value) -> Result<ParsedEdit, RpcError> {
    let start = parse_position(edit.get("start"))?;
    let end = parse_position(edit.get("end"))?;
    if start.0 != end.0 {
        return Err(RpcError::invalid_position("edit spans multiple lines"));
    }
    let text = edit
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("edit text is required"))?;
    Ok(ParsedEdit {
        line: start.0,
        start: start.1,
        end: end.1,
        text: text.to_string(),
    })
}

fn parse_position(position: Option<&Value>) -> Result<(usize, usize), RpcError> {
    let position = position.ok_or_else(|| RpcError::invalid_params("edit position is required"))?;
    let line = position
        .get("line")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| RpcError::invalid_position("edit line is out of range"))?;
    let column = position
        .get("byte_column")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| RpcError::invalid_position("edit column is out of range"))?;
    Ok((line, column))
}

fn validate_edits(lines: &[String], edits: &[ParsedEdit]) -> Result<(), RpcError> {
    for edit in edits {
        let line = lines
            .get(edit.line)
            .ok_or_else(|| RpcError::invalid_position("edit line is out of range"))?;
        if edit.start > edit.end
            || edit.end > line.len()
            || !line.is_char_boundary(edit.start)
            || !line.is_char_boundary(edit.end)
        {
            return Err(RpcError::invalid_position("edit column is out of range"));
        }
    }
    if edits
        .windows(2)
        .any(|pair| pair[0].line == pair[1].line && pair[1].start < pair[0].end)
    {
        return Err(RpcError::invalid_position("edits overlap"));
    }
    Ok(())
}
