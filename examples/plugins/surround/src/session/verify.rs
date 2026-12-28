use kawi_plugin_sdk::types::{
    LineRange, Position as HostPosition, Selection as HostSelection, State,
};

use super::failure::Failure;
use super::{MODE_NORMAL, MODE_VISUAL};

pub(super) fn validate_line_reply(
    state: &State,
    row: u32,
    range: LineRange,
) -> Result<String, Failure> {
    if range.buffer != state.buffer || range.revision != state.revision || range.start_line != row {
        return Err(Failure::InvalidRead);
    }
    match range.lines.as_slice() {
        [line] => Ok(line.clone()),
        _ => Err(Failure::InvalidRead),
    }
}

pub(super) fn same_state(left: &State, right: &State) -> bool {
    left.buffer == right.buffer
        && left.revision == right.revision
        && left.path == right.path
        && left.language == right.language
        && left.mode == right.mode
        && same_position(&left.cursor, &right.cursor)
        && same_selection_option(&left.selection, &right.selection)
        && left.text == right.text
}

pub(super) fn matches_cursor_restore(
    original: &State,
    revision: u64,
    cursor: &HostPosition,
    actual: &State,
) -> bool {
    actual.buffer == original.buffer
        && actual.revision == revision
        && actual.mode == MODE_NORMAL
        && same_position(&actual.cursor, cursor)
        && actual.selection.is_none()
}

pub(super) fn matches_selection_restore(
    original: &State,
    revision: u64,
    expected: &HostSelection,
    head: &HostPosition,
    actual: &State,
) -> bool {
    actual.buffer == original.buffer
        && actual.revision == revision
        && actual.mode == MODE_VISUAL
        && same_position(&actual.cursor, head)
        && actual
            .selection
            .as_ref()
            .is_some_and(|selection| same_selection(selection, expected))
}

pub(super) fn copy_position(position: &HostPosition) -> HostPosition {
    HostPosition {
        line: position.line,
        byte_column: position.byte_column,
    }
}

fn same_position(left: &HostPosition, right: &HostPosition) -> bool {
    left.line == right.line && left.byte_column == right.byte_column
}

fn same_selection(left: &HostSelection, right: &HostSelection) -> bool {
    same_position(&left.start, &right.start) && same_position(&left.end, &right.end)
}

fn same_selection_option(left: &Option<HostSelection>, right: &Option<HostSelection>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => same_selection(left, right),
        _ => false,
    }
}
