use super::super::verify::{matches_cursor_restore, matches_selection_restore};
use super::{host_selection, position, state};

#[test]
fn accepts_a_matching_cursor_restore_state() {
    let original = state("normal", position(0, 2), None);
    let mut actual = state("normal", position(0, 5), None);
    actual.revision = 12;
    assert!(matches_cursor_restore(
        &original,
        12,
        &position(0, 5),
        &actual
    ));
}

#[test]
fn rejects_cursor_restore_state_mismatches() {
    let original = state("normal", position(0, 2), None);
    let mut actual = state("normal", position(0, 5), None);
    actual.revision = 12;
    assert!(!matches_cursor_restore(
        &original,
        11,
        &position(0, 5),
        &actual
    ));
    assert!(!matches_cursor_restore(
        &original,
        12,
        &position(0, 4),
        &actual
    ));
    let mut visual = state("visual", position(0, 5), None);
    visual.revision = 12;
    assert!(!matches_cursor_restore(
        &original,
        12,
        &position(0, 5),
        &visual
    ));
    let mut selected = state(
        "normal",
        position(0, 5),
        Some(host_selection(position(0, 0), position(0, 5))),
    );
    selected.revision = 12;
    assert!(!matches_cursor_restore(
        &original,
        12,
        &position(0, 5),
        &selected
    ));
}

#[test]
fn accepts_matching_forward_and_reversed_selection_restores() {
    let original = state("visual", position(0, 4), None);
    let expected = host_selection(position(0, 1), position(0, 4));
    let mut forward = state("visual", position(0, 4), Some(expected));
    forward.revision = 12;
    assert!(matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 4),
        &forward
    ));
    let mut reversed = state(
        "visual",
        position(0, 1),
        Some(host_selection(position(0, 1), position(0, 4))),
    );
    reversed.revision = 12;
    assert!(matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 1),
        &reversed
    ));
}

#[test]
fn rejects_selection_restore_state_mismatches() {
    let original = state("visual", position(0, 4), None);
    let expected = host_selection(position(0, 1), position(0, 4));
    let mut actual = state("visual", position(0, 4), Some(expected));
    actual.revision = 12;
    assert!(!matches_selection_restore(
        &original,
        11,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 4),
        &actual
    ));
    assert!(!matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 5)),
        &position(0, 4),
        &actual
    ));
    assert!(!matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 1),
        &actual
    ));
    let mut normal = state(
        "normal",
        position(0, 4),
        Some(host_selection(position(0, 1), position(0, 4))),
    );
    normal.revision = 12;
    assert!(!matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 4),
        &normal
    ));
    let mut unselected = state("visual", position(0, 4), None);
    unselected.revision = 12;
    assert!(!matches_selection_restore(
        &original,
        12,
        &host_selection(position(0, 1), position(0, 4)),
        &position(0, 4),
        &unselected
    ));
}
