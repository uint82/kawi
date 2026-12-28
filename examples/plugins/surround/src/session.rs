use kawi_plugin_sdk::types::{
    Edit as HostEdit, Error, Position as HostPosition, Selection as HostSelection, State,
};
use kawi_plugin_sdk::{editor_control, editor_read, editor_write};

use crate::delimiter::{Operation, ResolvedCommand};
use crate::plan::{self, Action, Context, Edit, Mode, Plan, Restore, SelectionRestore};
use crate::target::{LocalLines, Position, Selection};

mod failure;
#[cfg(test)]
mod tests;
mod verify;

use failure::{capability_or, plan_failure, write_failure, Failure};
use verify::{
    copy_position, matches_cursor_restore, matches_selection_restore, same_state,
    validate_line_reply,
};

const MODE_NORMAL: &str = "normal";
const MODE_VISUAL: &str = "visual";
const SINGLE_LINE: u32 = 1;

pub fn run(command: ResolvedCommand) -> Result<(), Error> {
    execute(command).map_err(Failure::into_error)
}

fn execute(command: ResolvedCommand) -> Result<(), Failure> {
    let state = read_state()?;
    let action = command_action(command)?;
    let mode = parse_mode(&state.mode)?;
    let cursor = local_position(&state.cursor)?;
    let selection = state.selection.as_ref().map(local_selection).transpose()?;
    let plan = plan_edit(&state, action, mode, cursor, selection)?;
    probe_control(&state)?;
    let revision = write_plan(&state, &plan)?;
    restore(&state, &plan, revision)
}

fn read_state() -> Result<State, Failure> {
    editor_read::get_state(false).map_err(|error| capability_or(&error, Failure::InvalidRead))
}

fn command_action(command: ResolvedCommand) -> Result<Action, Failure> {
    match command.operation {
        Operation::Add => command.family.map(Action::Add).ok_or(Failure::InvalidPlan),
        Operation::Change => command
            .family
            .map(Action::Change)
            .ok_or(Failure::InvalidPlan),
        Operation::Delete => Ok(Action::Delete),
    }
}

fn parse_mode(mode: &str) -> Result<Mode, Failure> {
    match mode {
        MODE_NORMAL => Ok(Mode::Normal),
        MODE_VISUAL => Ok(Mode::Visual),
        _ => Err(Failure::UnsupportedMode),
    }
}

fn plan_edit(
    state: &State,
    action: Action,
    mode: Mode,
    cursor: Position,
    selection: Option<Selection>,
) -> Result<Plan, Failure> {
    let rows = required_rows(mode, cursor, selection)?;
    let lines = read_lines(state, &rows)?;
    let context = Context {
        mode,
        cursor,
        selection,
        lines: LocalLines::from_sorted_rows(&lines),
    };
    plan::plan(action, &context).map_err(plan_failure)
}

fn required_rows(
    mode: Mode,
    cursor: Position,
    selection: Option<Selection>,
) -> Result<Vec<u32>, Failure> {
    match mode {
        Mode::Normal => Ok(vec![host_line(cursor.line).ok_or(Failure::InvalidRead)?]),
        Mode::Visual => visual_rows(selection.ok_or(Failure::EmptySelection)?),
    }
}

fn visual_rows(selection: Selection) -> Result<Vec<u32>, Failure> {
    let mut rows = vec![
        host_line(selection.start.line).ok_or(Failure::InvalidRead)?,
        host_line(selection.end.line).ok_or(Failure::InvalidRead)?,
    ];
    if selection.end.byte_column == 0 {
        if let Some(previous) = selection.end.line.checked_sub(1) {
            rows.push(host_line(previous).ok_or(Failure::InvalidRead)?);
        }
    }
    rows.sort_unstable();
    rows.dedup();
    Ok(rows)
}

fn read_lines(state: &State, rows: &[u32]) -> Result<Vec<(usize, String)>, Failure> {
    let mut lines = Vec::with_capacity(rows.len());
    for &row in rows {
        let range = editor_read::get_lines(row, SINGLE_LINE)
            .map_err(|error| capability_or(&error, Failure::InvalidRead))?;
        let text = validate_line_reply(state, row, range)?;
        let row = usize::try_from(row).map_err(|_| Failure::InvalidRead)?;
        lines.push((row, text));
    }
    Ok(lines)
}

fn probe_control(state: &State) -> Result<(), Failure> {
    let cursor =
        host_position(local_position(&state.cursor)?).map_err(|_| Failure::ControlProbe)?;
    let returned = editor_control::set_cursor(state.buffer, cursor)
        .map_err(|error| capability_or(&error, Failure::ControlProbe))?;
    if same_state(&returned, state) {
        Ok(())
    } else {
        Err(Failure::ControlProbe)
    }
}

fn write_plan(state: &State, plan: &Plan) -> Result<u64, Failure> {
    let edits = plan
        .edits()
        .iter()
        .map(host_edit)
        .collect::<Result<Vec<_>, _>>()?;
    editor_write::apply_edit(state.buffer, state.revision, &edits)
        .map_err(|error| write_failure(&error))
}

fn restore(state: &State, plan: &Plan, revision: u64) -> Result<(), Failure> {
    match plan.restore() {
        Restore::Cursor(position) => restore_cursor(state, position, revision),
        Restore::Selection(selection) => restore_selection(state, selection, revision),
    }
}

fn restore_cursor(state: &State, position: Position, revision: u64) -> Result<(), Failure> {
    let cursor = host_position(position).map_err(|_| Failure::RestoreFailed)?;
    let expected = copy_position(&cursor);
    let returned =
        editor_control::set_cursor(state.buffer, cursor).map_err(|_| Failure::RestoreFailed)?;
    if matches_cursor_restore(state, revision, &expected, &returned) {
        Ok(())
    } else {
        Err(Failure::RestoreFailed)
    }
}

fn restore_selection(
    state: &State,
    selection: SelectionRestore,
    revision: u64,
) -> Result<(), Failure> {
    let anchor_head = selection.anchor_head();
    let input = host_selection(anchor_head).map_err(|_| Failure::RestoreFailed)?;
    let expected = host_selection(Selection {
        start: selection.start,
        end: selection.end,
    })
    .map_err(|_| Failure::RestoreFailed)?;
    let expected_head = host_position(anchor_head.end).map_err(|_| Failure::RestoreFailed)?;
    let returned = editor_control::set_selection(state.buffer, Some(input))
        .map_err(|_| Failure::RestoreFailed)?;
    if matches_selection_restore(state, revision, &expected, &expected_head, &returned) {
        Ok(())
    } else {
        Err(Failure::RestoreFailed)
    }
}

fn host_edit(edit: &Edit) -> Result<HostEdit, Failure> {
    Ok(HostEdit {
        start: host_position(edit.start)?,
        end: host_position(edit.end)?,
        text: edit.text.to_string(),
    })
}

fn host_selection(selection: Selection) -> Result<HostSelection, Failure> {
    Ok(HostSelection {
        start: host_position(selection.start)?,
        end: host_position(selection.end)?,
    })
}

fn host_position(position: Position) -> Result<HostPosition, Failure> {
    Ok(HostPosition {
        line: host_line(position.line).ok_or(Failure::InvalidPlan)?,
        byte_column: host_column(position.byte_column).ok_or(Failure::InvalidPlan)?,
    })
}

fn host_line(line: usize) -> Option<u32> {
    u32::try_from(line).ok()
}

fn host_column(column: usize) -> Option<u32> {
    u32::try_from(column).ok()
}

fn local_position(position: &HostPosition) -> Result<Position, Failure> {
    let line = usize::try_from(position.line).map_err(|_| Failure::InvalidRead)?;
    let column = usize::try_from(position.byte_column).map_err(|_| Failure::InvalidRead)?;
    Ok(Position::new(line, column))
}

fn local_selection(selection: &HostSelection) -> Result<Selection, Failure> {
    Ok(Selection {
        start: local_position(&selection.start)?,
        end: local_position(&selection.end)?,
    })
}
