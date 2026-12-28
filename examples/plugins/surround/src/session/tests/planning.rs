use super::super::failure::Failure;
use super::super::{command_action, parse_mode, required_rows};
use crate::delimiter::{Family, Operation, ResolvedCommand};
use crate::plan::{Action, Mode};
use crate::target::{Position, Selection};

#[test]
fn parses_normal_and_visual_modes() {
    assert_eq!(parse_mode("normal"), Ok(Mode::Normal));
    assert_eq!(parse_mode("visual"), Ok(Mode::Visual));
}

#[test]
fn rejects_every_unsupported_mode() {
    for mode in ["insert", "replace", "command", "search", "Visual", ""] {
        assert_eq!(parse_mode(mode), Err(Failure::UnsupportedMode), "{mode}");
    }
}

#[test]
fn normal_mode_reads_only_the_cursor_row() {
    let cursor = Position::new(12, 3);
    assert_eq!(required_rows(Mode::Normal, cursor, None), Ok(vec![12]));
}

#[test]
fn visual_same_line_reads_one_row() {
    let selection = Selection {
        start: Position::new(4, 1),
        end: Position::new(4, 6),
    };
    let rows = required_rows(Mode::Visual, Position::new(4, 6), Some(selection));
    assert_eq!(rows, Ok(vec![4]));
}

#[test]
fn visual_span_skips_interior_rows() {
    let selection = Selection {
        start: Position::new(2, 1),
        end: Position::new(9, 4),
    };
    let rows = required_rows(Mode::Visual, Position::new(9, 4), Some(selection));
    assert_eq!(rows, Ok(vec![2, 9]));
}

#[test]
fn visual_line_start_end_reads_the_previous_row() {
    let selection = Selection {
        start: Position::new(2, 1),
        end: Position::new(9, 0),
    };
    let rows = required_rows(Mode::Visual, Position::new(9, 0), Some(selection));
    assert_eq!(rows, Ok(vec![2, 8, 9]));
}

#[test]
fn visual_previous_row_is_requested_once() {
    let selection = Selection {
        start: Position::new(8, 1),
        end: Position::new(9, 0),
    };
    let rows = required_rows(Mode::Visual, Position::new(9, 0), Some(selection));
    assert_eq!(rows, Ok(vec![8, 9]));
}

#[test]
fn visual_mode_requires_a_selection() {
    let rows = required_rows(Mode::Visual, Position::new(0, 0), None);
    assert_eq!(rows, Err(Failure::EmptySelection));
}

#[test]
fn maps_add_and_change_commands_to_plan_actions() {
    let add = ResolvedCommand {
        operation: Operation::Add,
        family: Some(Family::PARENS),
    };
    let change = ResolvedCommand {
        operation: Operation::Change,
        family: Some(Family::BRACES),
    };
    let delete = ResolvedCommand {
        operation: Operation::Delete,
        family: None,
    };
    assert_eq!(command_action(add), Ok(Action::Add(Family::PARENS)));
    assert_eq!(command_action(change), Ok(Action::Change(Family::BRACES)));
    assert_eq!(command_action(delete), Ok(Action::Delete));
}

#[test]
fn add_and_change_require_a_family() {
    for operation in [Operation::Add, Operation::Change] {
        let command = ResolvedCommand {
            operation,
            family: None,
        };
        assert_eq!(command_action(command), Err(Failure::InvalidPlan));
    }
}
