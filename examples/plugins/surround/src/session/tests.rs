mod failures;
mod planning;
mod probe;
mod restore;

use kawi_plugin_sdk::types::{
    Error, LineRange, Position as HostPosition, Selection as HostSelection, State,
};

fn position(line: u32, byte_column: u32) -> HostPosition {
    HostPosition { line, byte_column }
}

fn host_selection(start: HostPosition, end: HostPosition) -> HostSelection {
    HostSelection { start, end }
}

fn visual_state() -> State {
    state(
        "visual",
        position(0, 4),
        Some(host_selection(position(0, 1), position(0, 4))),
    )
}

fn state(mode: &str, cursor: HostPosition, selection: Option<HostSelection>) -> State {
    State {
        buffer: 7,
        revision: 11,
        path: Some("src/main.rs".to_string()),
        language: Some("rust".to_string()),
        mode: mode.to_string(),
        cursor,
        selection,
        text: None,
        resolved_path: Some("/workspace/src/main.rs".to_string()),
    }
}

fn line_range(buffer: u64, revision: u64, start_line: u32, lines: &[&str]) -> LineRange {
    LineRange {
        buffer,
        revision,
        start_line,
        lines: lines.iter().map(|line| (*line).to_string()).collect(),
    }
}

fn host_error(code: i32) -> Error {
    Error {
        code,
        message: "raw host detail".to_string(),
        capability: Some("editor.read".to_string()),
    }
}
