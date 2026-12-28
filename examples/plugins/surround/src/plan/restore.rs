use super::{Context, Direction, Edit, PlanError, Restore, SelectionRestore};
use crate::pair::Pair;
use crate::target::{self, LocalLines, Position, Selection, Target, TargetError};

pub(super) fn normal_cursor(cursor: Position, edits: &[Edit; 2]) -> Restore {
    Restore::Cursor(map_position(cursor, edits))
}

pub(super) fn visual(
    context: &Context<'_>,
    target: Target,
    edits: &[Edit; 2],
) -> Result<Restore, PlanError> {
    let selection = context.selection.ok_or(PlanError::MissingSelection)?;
    let last = target::last_scalar(&context.lines, target)?;
    Ok(Restore::Selection(SelectionRestore {
        start: map_position(target.start, edits),
        end: map_position(last, edits),
        direction: direction(context.cursor, selection),
    }))
}

pub(super) fn cursor_after_delete(
    lines: &LocalLines<'_>,
    cursor: Position,
    pair: Pair,
) -> Result<Position, TargetError> {
    if cursor.line != pair.open.line
        || cursor.byte_column < pair.open.byte_column
        || cursor.byte_column > pair.close.byte_column
    {
        return Err(TargetError::InvalidPosition);
    }
    if cursor == pair.open || cursor == pair.close {
        if is_empty(pair) {
            return empty_open_position(lines, pair);
        }
        if cursor == pair.open {
            return Ok(pair.open);
        }
        return closed_cursor_position(lines, pair);
    }
    let open_length = pair.family.open().len();
    Ok(Position::new(cursor.line, cursor.byte_column - open_length))
}

fn closed_cursor_position(lines: &LocalLines<'_>, pair: Pair) -> Result<Position, TargetError> {
    let last =
        target::previous_scalar_on_line(lines, pair.close)?.ok_or(TargetError::InvalidPosition)?;
    Ok(Position::new(
        pair.close.line,
        last.position.byte_column - pair.family.open().len(),
    ))
}

fn is_empty(pair: Pair) -> bool {
    pair.open.line == pair.close.line
        && pair.close.byte_column == pair.open.byte_column + pair.family.open().len()
}

fn empty_open_position(lines: &LocalLines<'_>, pair: Pair) -> Result<Position, TargetError> {
    let line = target::validated_line(lines, pair.close)?;
    let open = pair.open.byte_column;
    let close_end = pair.close.byte_column + pair.family.close().len();
    let prefix = line.get(..open).ok_or(TargetError::InvalidPosition)?;
    let suffix = line.get(close_end..).ok_or(TargetError::InvalidPosition)?;
    if !suffix.is_empty() {
        return Ok(pair.open);
    }
    let byte_column = prefix
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index);
    Ok(Position::new(pair.open.line, byte_column))
}

fn direction(cursor: Position, selection: Selection) -> Direction {
    if cursor == selection.start {
        Direction::Reversed
    } else if cursor == selection.end || selection.start.line == selection.end.line {
        Direction::Forward
    } else if cursor.line == selection.start.line {
        Direction::Reversed
    } else {
        Direction::Forward
    }
}

fn map_position(position: Position, edits: &[Edit; 2]) -> Position {
    let mut added = 0;
    let mut removed = 0;
    for edit in edits {
        if position.line != edit.start.line {
            continue;
        }
        if edit.start == edit.end {
            if position.byte_column >= edit.start.byte_column {
                added += edit.text.len();
            }
        } else if position.byte_column >= edit.end.byte_column {
            added += edit.text.len();
            removed += edit.end.byte_column - edit.start.byte_column;
        }
    }
    Position::new(position.line, position.byte_column + added - removed)
}

#[cfg(test)]
mod tests;
