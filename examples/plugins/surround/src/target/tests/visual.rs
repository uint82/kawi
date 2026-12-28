use super::{lines, target};
use crate::target::{
    last_scalar, previous_scalar_on_line, scalar_at, visual_target, LocalLines, Position, Scalar,
    Selection, TargetError,
};

#[test]
fn visual_target_includes_the_scalar_at_a_mid_line_endpoint() {
    let lines = lines(&["abc"]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 0),
        end: Position::new(0, 1),
    };
    assert_eq!(
        visual_target(&local, selection).unwrap(),
        target((0, 0), (0, 2))
    );
}

#[test]
fn visual_target_excludes_a_line_ending_at_end_of_line() {
    let lines = lines(&["abc"]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 1),
        end: Position::new(0, 3),
    };
    let visual = visual_target(&local, selection).unwrap();
    assert_eq!(visual, target((0, 1), (0, 3)));
    assert_eq!(last_scalar(&local, visual).unwrap(), Position::new(0, 2));
}

#[test]
fn visual_target_spans_rows_and_ends_on_the_last_selected_scalar() {
    let lines = lines(&["ab", "cd"]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 1),
        end: Position::new(1, 1),
    };
    assert_eq!(
        visual_target(&local, selection).unwrap(),
        target((0, 1), (1, 2))
    );
}

#[test]
fn visual_target_uses_an_empty_final_row_to_include_the_previous_line_ending() {
    let lines = lines(&["ab", ""]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 1),
        end: Position::new(1, 0),
    };
    let visual = visual_target(&local, selection).unwrap();
    assert_eq!(visual, target((0, 1), (1, 0)));
    assert_eq!(last_scalar(&local, visual).unwrap(), Position::new(0, 2));
}

#[test]
fn visual_target_starts_at_a_line_ending_scalar() {
    let lines = lines(&["ab", ""]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 2),
        end: Position::new(1, 0),
    };
    let visual = visual_target(&local, selection).unwrap();
    assert_eq!(visual, target((0, 2), (1, 0)));
    assert_eq!(last_scalar(&local, visual).unwrap(), Position::new(0, 2));
}

#[test]
fn visual_target_supports_multibyte_scalars_at_both_endpoints() {
    let lines = lines(&["éa"]);
    let local = LocalLines::new(&lines, 0);
    let selection = Selection {
        start: Position::new(0, 0),
        end: Position::new(0, 2),
    };
    assert_eq!(
        visual_target(&local, selection).unwrap(),
        target((0, 0), (0, 3))
    );
    let single = Selection {
        start: Position::new(0, 0),
        end: Position::new(0, 0),
    };
    assert_eq!(
        visual_target(&local, single).unwrap(),
        target((0, 0), (0, 2))
    );
}

#[test]
fn visual_target_rejects_empty_and_reversed_selections() {
    let lines = lines(&["éa", "b"]);
    let local = LocalLines::new(&lines, 0);
    let empty = Selection {
        start: Position::new(0, 3),
        end: Position::new(0, 3),
    };
    let reversed = Selection {
        start: Position::new(0, 2),
        end: Position::new(0, 0),
    };
    assert_eq!(
        visual_target(&local, empty),
        Err(TargetError::EmptySelection)
    );
    assert_eq!(
        visual_target(&local, reversed),
        Err(TargetError::ReversedSelection)
    );
}

#[test]
fn visual_target_rejects_invalid_and_missing_selections() {
    let lines = lines(&["éa", "b"]);
    let local = LocalLines::new(&lines, 0);
    let mid_scalar = Selection {
        start: Position::new(0, 0),
        end: Position::new(0, 1),
    };
    let missing = Selection {
        start: Position::new(0, 0),
        end: Position::new(2, 0),
    };
    assert_eq!(
        visual_target(&local, mid_scalar),
        Err(TargetError::InvalidPosition)
    );
    assert_eq!(
        visual_target(&local, missing),
        Err(TargetError::MissingLine)
    );
}

#[test]
fn last_scalar_uses_the_previous_content_scalar_on_the_same_row() {
    let lines = lines(&["café"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        last_scalar(&local, target((0, 0), (0, 5))).unwrap(),
        Position::new(0, 3)
    );
}

#[test]
fn last_scalar_requires_the_previous_row_for_a_line_ending() {
    let single_row = lines(&["ab"]);
    let local = LocalLines::new(&single_row, 0);
    assert_eq!(
        last_scalar(&local, target((0, 1), (1, 0))),
        Err(TargetError::MissingLine)
    );
    let empty_final_row = lines(&["ab", ""]);
    let local = LocalLines::new(&empty_final_row, 0);
    assert_eq!(
        last_scalar(&local, target((0, 1), (1, 0))).unwrap(),
        Position::new(0, 2)
    );
}

#[test]
fn scalar_at_respects_utf8_boundaries() {
    let lines = lines(&["éa"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        scalar_at(&local, Position::new(0, 0)).unwrap(),
        Some(Scalar {
            value: 'é',
            position: Position::new(0, 0),
        })
    );
    assert_eq!(
        scalar_at(&local, Position::new(0, 2)).unwrap(),
        Some(Scalar {
            value: 'a',
            position: Position::new(0, 2),
        })
    );
    assert_eq!(scalar_at(&local, Position::new(0, 3)).unwrap(), None);
    assert_eq!(
        scalar_at(&local, Position::new(0, 1)),
        Err(TargetError::InvalidPosition)
    );
}

#[test]
fn previous_scalar_on_line_respects_utf8_boundaries() {
    let lines = lines(&["éa"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        previous_scalar_on_line(&local, Position::new(0, 0)).unwrap(),
        None
    );
    assert_eq!(
        previous_scalar_on_line(&local, Position::new(0, 2)).unwrap(),
        Some(Scalar {
            value: 'é',
            position: Position::new(0, 0),
        })
    );
    assert_eq!(
        previous_scalar_on_line(&local, Position::new(0, 1)),
        Err(TargetError::InvalidPosition)
    );
}
