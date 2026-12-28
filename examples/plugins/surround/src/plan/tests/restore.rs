use super::{applied, plan_normal, plan_visual, VisualCase};
use crate::delimiter::Family;
use crate::plan::{Action, Direction, Restore, SelectionRestore};
use crate::target::{Position, Selection};

#[test]
fn visual_add_shifts_both_endpoints_past_the_opening_token() {
    let plan = plan_visual(VisualCase {
        texts: &["say hello now"],
        selection: ((0, 4), (0, 8)),
        cursor: (0, 8),
        action: Action::Add(Family::PARENS),
    })
    .unwrap();
    assert_eq!(applied(&["say hello now"], &plan), ["say (hello) now"]);
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 5),
            end: Position::new(0, 9),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_change_keeps_endpoints_after_equal_length_replacement() {
    let plan = plan_visual(VisualCase {
        texts: &["say (hi) now"],
        selection: ((0, 5), (0, 6)),
        cursor: (0, 6),
        action: Action::Change(Family::BRACKETS),
    })
    .unwrap();
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 5),
            end: Position::new(0, 6),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_delete_shifts_endpoints_left_only_on_the_opening_row() {
    let plan = plan_visual(VisualCase {
        texts: &["(a", "b)"],
        selection: ((0, 1), (1, 0)),
        cursor: (1, 0),
        action: Action::Delete,
    })
    .unwrap();
    assert_eq!(applied(&["(a", "b)"], &plan), ["a", "b"]);
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 0),
            end: Position::new(1, 0),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_delete_shifts_a_single_row_target_back_by_the_opening() {
    let plan = plan_visual(VisualCase {
        texts: &["say (hi) now"],
        selection: ((0, 5), (0, 6)),
        cursor: (0, 6),
        action: Action::Delete,
    })
    .unwrap();
    assert_eq!(applied(&["say (hi) now"], &plan), ["say hi now"]);
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 4),
            end: Position::new(0, 5),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_add_maps_a_line_ending_last_scalar_through_the_opening() {
    let plan = plan_visual(VisualCase {
        texts: &["ab", ""],
        selection: ((0, 1), (1, 0)),
        cursor: (1, 0),
        action: Action::Add(Family::PARENS),
    })
    .unwrap();
    assert_eq!(applied(&["ab", ""], &plan), ["a(b", ")"]);
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 2),
            end: Position::new(0, 3),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_add_maps_multibyte_first_and_last_scalars() {
    let plan = plan_visual(VisualCase {
        texts: &["aéé"],
        selection: ((0, 1), (0, 3)),
        cursor: (0, 3),
        action: Action::Add(Family::PARENS),
    })
    .unwrap();
    assert_eq!(applied(&["aéé"], &plan), ["a(éé)"]);
    assert_eq!(
        plan.restore(),
        Restore::Selection(SelectionRestore {
            start: Position::new(0, 2),
            end: Position::new(0, 4),
            direction: Direction::Forward,
        })
    );
}

#[test]
fn visual_restore_reverses_when_cursor_is_the_lower_endpoint() {
    let plan = plan_visual(VisualCase {
        texts: &["say (hello) now"],
        selection: ((0, 5), (0, 9)),
        cursor: (0, 5),
        action: Action::Change(Family::BRACKETS),
    })
    .unwrap();
    let Restore::Selection(selection) = plan.restore() else {
        panic!("expected selection restore");
    };
    assert_eq!(
        selection,
        SelectionRestore {
            start: Position::new(0, 5),
            end: Position::new(0, 9),
            direction: Direction::Reversed,
        }
    );
    assert_eq!(
        selection.anchor_head(),
        Selection {
            start: Position::new(0, 9),
            end: Position::new(0, 5),
        }
    );
}

#[test]
fn visual_restore_keeps_forward_anchor_head_when_cursor_is_the_upper_endpoint() {
    let plan = plan_visual(VisualCase {
        texts: &["say (hello) now"],
        selection: ((0, 5), (0, 9)),
        cursor: (0, 9),
        action: Action::Change(Family::BRACKETS),
    })
    .unwrap();
    let Restore::Selection(selection) = plan.restore() else {
        panic!("expected selection restore");
    };
    assert_eq!(selection.direction, Direction::Forward);
    assert_eq!(
        selection.anchor_head(),
        Selection {
            start: Position::new(0, 5),
            end: Position::new(0, 9),
        }
    );
}

#[test]
fn visual_restore_uses_cursor_row_when_line_expansion_hides_endpoints() {
    for (cursor, expected) in [((0, 1), Direction::Reversed), ((1, 0), Direction::Forward)] {
        let plan = plan_visual(VisualCase {
            texts: &["ab", "cd"],
            selection: ((0, 0), (1, 2)),
            cursor,
            action: Action::Add(Family::PARENS),
        })
        .unwrap();
        let Restore::Selection(selection) = plan.restore() else {
            panic!("expected selection restore");
        };
        assert_eq!(selection.direction, expected);
    }
    let single_line = plan_visual(VisualCase {
        texts: &["abc"],
        selection: ((0, 0), (0, 3)),
        cursor: (0, 1),
        action: Action::Add(Family::PARENS),
    })
    .unwrap();
    let Restore::Selection(selection) = single_line.restore() else {
        panic!("expected selection restore");
    };
    assert_eq!(selection.direction, Direction::Forward);
}

#[test]
fn normal_add_shifts_cursor_past_the_opening_token() {
    let plan = plan_normal(&["abc"], (0, 1), Action::Add(Family::PARENS)).unwrap();
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 2)));
}

#[test]
fn normal_change_keeps_cursor_position_on_and_inside_replaced_delimiters() {
    for column in [0, 1, 2, 3] {
        let plan = plan_normal(&["(hi)"], (0, column), Action::Change(Family::BRACKETS)).unwrap();
        assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, column)));
    }
}

#[test]
fn normal_delete_moves_cursor_from_opening_to_first_content_scalar() {
    let plan = plan_normal(&["a(hi)"], (0, 1), Action::Delete).unwrap();
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 1)));
}

#[test]
fn normal_delete_moves_cursor_from_closing_to_last_content_scalar() {
    let plan = plan_normal(&["a(hi)"], (0, 4), Action::Delete).unwrap();
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 2)));
}

#[test]
fn normal_delete_shifts_cursor_inside_multibyte_content() {
    let plan = plan_normal(&["(café)"], (0, 4), Action::Delete).unwrap();
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 3)));
}

#[test]
fn normal_delete_clamps_empty_pair_cursor_after_remaining_suffix_to_open() {
    for column in [1, 2] {
        let plan = plan_normal(&["a()b"], (0, column), Action::Delete).unwrap();
        assert_eq!(applied(&["a()b"], &plan), ["ab"]);
        assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 1)));
    }
}

#[test]
fn normal_delete_clamps_empty_pair_cursor_to_last_ascii_content_scalar() {
    for column in [1, 2] {
        let plan = plan_normal(&["a()"], (0, column), Action::Delete).unwrap();
        assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 0)));
    }
}

#[test]
fn normal_delete_clamps_empty_pair_cursor_to_last_multibyte_scalar() {
    let plan = plan_normal(&["café()"], (0, 5), Action::Delete).unwrap();
    assert_eq!(applied(&["café()"], &plan), ["café"]);
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 3)));
}

#[test]
fn normal_delete_restores_empty_line_pair_to_column_zero() {
    let plan = plan_normal(&["()"], (0, 0), Action::Delete).unwrap();
    assert_eq!(applied(&["()"], &plan), [""]);
    assert_eq!(plan.restore(), Restore::Cursor(Position::new(0, 0)));
}
