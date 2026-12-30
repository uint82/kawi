use super::{map_hunks, untracked, SignFailure, SignKind};
use crate::diff::Hunk;

fn kinds(hunks: &[Hunk], len: usize) -> Vec<(usize, SignKind)> {
    map_hunks(hunks, len)
        .unwrap()
        .into_iter()
        .map(|sign| (sign.line, sign.kind))
        .collect()
}

#[test]
fn added_rows_are_marked_and_out_of_range_rows_are_skipped() {
    assert_eq!(
        kinds(
            &[Hunk {
                start: 1,
                added: 2,
                removed: 0
            }],
            4
        ),
        vec![(1, SignKind::Added), (2, SignKind::Added)]
    );
    assert_eq!(
        kinds(
            &[Hunk {
                start: 3,
                added: 3,
                removed: 0
            }],
            4
        ),
        vec![(3, SignKind::Added)]
    );
}

#[test]
fn deletions_mark_the_previous_row_or_row_zero() {
    assert_eq!(
        kinds(
            &[Hunk {
                start: 2,
                added: 0,
                removed: 1
            }],
            4
        ),
        vec![(1, SignKind::Deleted)]
    );
    assert_eq!(
        kinds(
            &[Hunk {
                start: 0,
                added: 0,
                removed: 1
            }],
            4
        ),
        vec![(0, SignKind::TopDeleted)]
    );
    assert!(kinds(
        &[Hunk {
            start: 0,
            added: 0,
            removed: 1
        }],
        0
    )
    .is_empty());
}

#[test]
fn change_marks_common_rows_then_extra_additions() {
    assert_eq!(
        kinds(
            &[Hunk {
                start: 1,
                added: 1,
                removed: 1
            }],
            4
        ),
        vec![(1, SignKind::Changed)]
    );
    assert_eq!(
        kinds(
            &[Hunk {
                start: 1,
                added: 3,
                removed: 1
            }],
            5
        ),
        vec![
            (1, SignKind::Changed),
            (2, SignKind::Added),
            (3, SignKind::Added)
        ]
    );
}

#[test]
fn longer_deletion_marks_the_final_common_row_changed_and_deleted() {
    assert_eq!(
        kinds(
            &[Hunk {
                start: 1,
                added: 1,
                removed: 3
            }],
            4
        ),
        vec![(1, SignKind::ChangedDeleted)]
    );
    assert_eq!(
        kinds(
            &[Hunk {
                start: 1,
                added: 2,
                removed: 4
            }],
            5
        ),
        vec![(1, SignKind::Changed), (2, SignKind::ChangedDeleted)]
    );
}

#[test]
fn later_hunks_overwrite_earlier_rows_without_duplicates() {
    assert_eq!(
        kinds(
            &[
                Hunk {
                    start: 1,
                    added: 1,
                    removed: 0
                },
                Hunk {
                    start: 1,
                    added: 0,
                    removed: 1
                }
            ],
            4
        ),
        vec![(0, SignKind::Deleted), (1, SignKind::Added)]
    );
    assert_eq!(
        kinds(
            &[
                Hunk {
                    start: 1,
                    added: 1,
                    removed: 0
                },
                Hunk {
                    start: 2,
                    added: 0,
                    removed: 1
                }
            ],
            4
        ),
        vec![(1, SignKind::Deleted)]
    );
}

#[test]
fn untracked_marks_every_line_and_enforces_the_cap() {
    assert_eq!(untracked(2).unwrap().len(), 2);
    assert_eq!(untracked(0).unwrap().len(), 0);
    assert_eq!(
        untracked(crate::limits::MAX_SIGN_COUNT + 1),
        Err(SignFailure::TooManySigns)
    );
}

#[test]
fn glyphs_and_groups_follow_the_contract() {
    assert_eq!(
        (SignKind::Added.glyph(), SignKind::Added.group()),
        ("┃", "added")
    );
    assert_eq!(
        (SignKind::Changed.glyph(), SignKind::Changed.group()),
        ("┃", "changed")
    );
    assert_eq!(
        (
            SignKind::ChangedDeleted.glyph(),
            SignKind::ChangedDeleted.group()
        ),
        ("~", "changed")
    );
    assert_eq!(
        (SignKind::Deleted.glyph(), SignKind::Deleted.group()),
        ("▔", "deleted")
    );
    assert_eq!(
        (SignKind::TopDeleted.glyph(), SignKind::TopDeleted.group()),
        ("▁", "deleted")
    );
    assert_eq!(
        (SignKind::Untracked.glyph(), SignKind::Untracked.group()),
        ("┆", "untracked")
    );
}
