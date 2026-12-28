use super::{direction, map_position, normal_cursor};
use crate::plan::{Direction, Edit, Restore};
use crate::target::{Position, Selection};

fn position(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

#[test]
fn maps_positions_through_opening_insertion_without_double_shifting() {
    let edits = [
        Edit {
            start: position(0, 1),
            end: position(0, 1),
            text: "(",
        },
        Edit {
            start: position(0, 3),
            end: position(0, 3),
            text: ")",
        },
    ];
    assert_eq!(map_position(position(0, 1), &edits), position(0, 2));
    assert_eq!(map_position(position(0, 2), &edits), position(0, 3));
    assert_eq!(map_position(position(1, 2), &edits), position(1, 2));
}

#[test]
fn keeps_positions_unchanged_through_equal_length_replacements() {
    let edits = [
        Edit {
            start: position(0, 0),
            end: position(0, 1),
            text: "[",
        },
        Edit {
            start: position(0, 3),
            end: position(0, 4),
            text: "]",
        },
    ];
    assert_eq!(map_position(position(0, 1), &edits), position(0, 1));
    assert_eq!(map_position(position(0, 2), &edits), position(0, 2));
    assert_eq!(map_position(position(0, 3), &edits), position(0, 3));
}

#[test]
fn shifts_positions_left_for_removals_before_them_only() {
    let edits = [
        Edit {
            start: position(0, 0),
            end: position(0, 1),
            text: "",
        },
        Edit {
            start: position(0, 3),
            end: position(0, 4),
            text: "",
        },
    ];
    assert_eq!(map_position(position(0, 1), &edits), position(0, 0));
    assert_eq!(map_position(position(0, 2), &edits), position(0, 1));
    assert_eq!(map_position(position(1, 2), &edits), position(1, 2));
}

#[test]
fn normal_cursor_maps_through_insertions() {
    let inserted = [
        Edit {
            start: position(0, 1),
            end: position(0, 1),
            text: "(",
        },
        Edit {
            start: position(0, 3),
            end: position(0, 3),
            text: ")",
        },
    ];
    assert_eq!(
        normal_cursor(position(0, 2), &inserted),
        Restore::Cursor(position(0, 3))
    );
}

#[test]
fn normal_cursor_maps_through_replacements() {
    let replaced = [
        Edit {
            start: position(0, 0),
            end: position(0, 1),
            text: "[",
        },
        Edit {
            start: position(0, 3),
            end: position(0, 4),
            text: "]",
        },
    ];
    assert_eq!(
        normal_cursor(position(0, 1), &replaced),
        Restore::Cursor(position(0, 1))
    );
}

#[test]
fn uses_reversed_direction_for_the_lower_original_endpoint() {
    let selection = Selection {
        start: position(0, 2),
        end: position(0, 5),
    };
    assert_eq!(direction(position(0, 2), selection), Direction::Reversed);
    assert_eq!(direction(position(0, 5), selection), Direction::Forward);
}

#[test]
fn falls_back_to_forward_for_a_single_line_non_endpoint_cursor() {
    let selection = Selection {
        start: position(0, 0),
        end: position(0, 5),
    };
    assert_eq!(direction(position(0, 2), selection), Direction::Forward);
}

#[test]
fn uses_cursor_row_for_multiline_non_endpoint_direction() {
    let selection = Selection {
        start: position(0, 0),
        end: position(2, 3),
    };
    assert_eq!(direction(position(0, 0), selection), Direction::Reversed);
    assert_eq!(direction(position(0, 1), selection), Direction::Reversed);
    assert_eq!(direction(position(1, 1), selection), Direction::Forward);
    assert_eq!(direction(position(2, 0), selection), Direction::Forward);
    assert_eq!(direction(position(2, 3), selection), Direction::Forward);
}
