use super::{lines, target};
use crate::delimiter::Family;
use crate::pair::{find_adjacent, Pair};
use crate::target::{LocalLines, Position};

#[test]
fn visual_pair_matches_all_seven_families() {
    for family in Family::ALL {
        let lines = lines(&[&format!("{}x{}", family.open(), family.close())]);
        let local = LocalLines::new(&lines, 0);
        assert_eq!(
            find_adjacent(&local, target((0, 1), (0, 2))).unwrap(),
            Some(Pair {
                family,
                open: Position::new(0, 0),
                close: Position::new(0, 2),
            }),
            "{}",
            family.suffix()
        );
    }
}

#[test]
fn visual_pair_rejects_every_mismatched_family_combination() {
    for open_family in Family::ALL {
        for close_family in Family::ALL {
            if open_family == close_family {
                continue;
            }
            let lines = lines(&[&format!("{}x{}", open_family.open(), close_family.close())]);
            let local = LocalLines::new(&lines, 0);
            assert_eq!(
                find_adjacent(&local, target((0, 1), (0, 2))).unwrap(),
                None,
                "{} with {}",
                open_family.suffix(),
                close_family.suffix()
            );
        }
    }
}

#[test]
fn visual_pair_requires_delimiters_immediately_outside_the_target() {
    let lines = lines(&["x(a)y", "  (x)  ", "(x)"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_adjacent(&local, target((0, 0), (0, 1))).unwrap(), None);
    assert_eq!(find_adjacent(&local, target((0, 4), (0, 5))).unwrap(), None);
    assert_eq!(
        find_adjacent(&local, target((0, 2), (0, 3))).unwrap(),
        Some(Pair {
            family: Family::PARENS,
            open: Position::new(0, 1),
            close: Position::new(0, 3),
        })
    );
    assert_eq!(
        find_adjacent(&local, target((1, 3), (1, 4))).unwrap(),
        Some(Pair {
            family: Family::PARENS,
            open: Position::new(1, 2),
            close: Position::new(1, 4),
        })
    );
    assert_eq!(find_adjacent(&local, target((2, 1), (2, 3))).unwrap(), None);
}

#[test]
fn visual_pair_does_not_trim_whitespace_between_delimiters_and_selection() {
    let lines = lines(&["( x )"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_adjacent(&local, target((0, 2), (0, 3))).unwrap(), None);
    assert_eq!(
        find_adjacent(&local, target((0, 1), (0, 4))).unwrap(),
        Some(Pair {
            family: Family::PARENS,
            open: Position::new(0, 0),
            close: Position::new(0, 4),
        })
    );
}

#[test]
fn visual_pair_handles_line_boundaries_and_multiline_targets() {
    let lines = lines(&["a", "(a", "(a", "b)"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_adjacent(&local, target((0, 0), (0, 1))).unwrap(), None);
    assert_eq!(find_adjacent(&local, target((1, 1), (1, 2))).unwrap(), None);
    assert_eq!(
        find_adjacent(&local, target((2, 1), (3, 1))).unwrap(),
        Some(Pair {
            family: Family::PARENS,
            open: Position::new(2, 0),
            close: Position::new(3, 1),
        })
    );
}

#[test]
fn visual_pair_uses_utf8_byte_columns() {
    let lines = lines(&["(é)"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        find_adjacent(&local, target((0, 1), (0, 3))).unwrap(),
        Some(Pair {
            family: Family::PARENS,
            open: Position::new(0, 0),
            close: Position::new(0, 3),
        })
    );
}
