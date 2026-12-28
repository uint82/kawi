use super::*;
use crate::delimiter::Family;
use crate::target::{LocalLines, Position, Target};

mod visual;

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

fn open_position(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

fn target(start: (usize, usize), end: (usize, usize)) -> Target {
    Target {
        start: Position::new(start.0, start.1),
        end: Position::new(end.0, end.1),
    }
}

#[test]
fn finds_each_family_when_the_cursor_is_inside_on_or_at_a_delimiter() {
    let open = Position::new(0, 1);
    let close = Position::new(0, 6);
    for family in Family::ALL {
        let lines = lines(&[&format!(" {}word{} ", family.open(), family.close())]);
        let local = LocalLines::new(&lines, 0);
        for column in [1, 3, 6] {
            assert_eq!(
                find_enclosing(&local, open_position(0, column)).unwrap(),
                Some(Pair {
                    family,
                    open,
                    close,
                }),
                "{} at {column}",
                family.suffix()
            );
        }
    }
}

#[test]
fn returns_none_when_the_cursor_is_outside_a_pair() {
    let lines = lines(&[" (word) "]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_enclosing(&local, Position::new(0, 0)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(0, 7)).unwrap(), None);
}

#[test]
fn prefers_the_rightmost_enclosing_opening_in_same_family_nesting() {
    let lines = lines(&["(a(b)c)"]);
    let local = LocalLines::new(&lines, 0);
    let inner = Some(Pair {
        family: Family::PARENS,
        open: Position::new(0, 2),
        close: Position::new(0, 4),
    });
    let outer = Some(Pair {
        family: Family::PARENS,
        open: Position::new(0, 0),
        close: Position::new(0, 6),
    });
    assert_eq!(find_enclosing(&local, Position::new(0, 3)).unwrap(), inner);
    assert_eq!(find_enclosing(&local, Position::new(0, 2)).unwrap(), inner);
    assert_eq!(find_enclosing(&local, Position::new(0, 0)).unwrap(), outer);
    assert_eq!(find_enclosing(&local, Position::new(0, 1)).unwrap(), outer);
}

#[test]
fn matches_each_family_independently_in_mixed_nesting() {
    let lines = lines(&["([x])"]);
    let local = LocalLines::new(&lines, 0);
    let brackets = Some(Pair {
        family: Family::BRACKETS,
        open: Position::new(0, 1),
        close: Position::new(0, 3),
    });
    let parens = Some(Pair {
        family: Family::PARENS,
        open: Position::new(0, 0),
        close: Position::new(0, 4),
    });
    assert_eq!(
        find_enclosing(&local, Position::new(0, 2)).unwrap(),
        brackets
    );
    assert_eq!(
        find_enclosing(&local, Position::new(0, 1)).unwrap(),
        brackets
    );
    assert_eq!(find_enclosing(&local, Position::new(0, 0)).unwrap(), parens);
    assert_eq!(find_enclosing(&local, Position::new(0, 4)).unwrap(), parens);
}

#[test]
fn finds_a_quote_pair_from_a_word_or_space_inside() {
    let lines = lines(&["\"hello world\""]);
    let local = LocalLines::new(&lines, 0);
    let pair = Some(Pair {
        family: Family::DOUBLE_QUOTES,
        open: Position::new(0, 0),
        close: Position::new(0, 12),
    });
    for column in [1, 6, 11] {
        assert_eq!(
            find_enclosing(&local, Position::new(0, column)).unwrap(),
            pair
        );
    }
}

#[test]
fn separates_two_quote_pairs_and_returns_none_between_them() {
    let lines = lines(&["\"a\" \"b\""]);
    let local = LocalLines::new(&lines, 0);
    let first = Some(Pair {
        family: Family::DOUBLE_QUOTES,
        open: Position::new(0, 0),
        close: Position::new(0, 2),
    });
    let second = Some(Pair {
        family: Family::DOUBLE_QUOTES,
        open: Position::new(0, 4),
        close: Position::new(0, 6),
    });
    assert_eq!(find_enclosing(&local, Position::new(0, 1)).unwrap(), first);
    assert_eq!(find_enclosing(&local, Position::new(0, 3)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(0, 5)).unwrap(), second);
}

#[test]
fn ignores_unmatched_and_trailing_delimiters() {
    let lines = lines(&["(x", "x)", "((x)"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_enclosing(&local, Position::new(0, 1)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(1, 0)).unwrap(), None);
    let pair = find_enclosing(&local, Position::new(2, 2))
        .unwrap()
        .unwrap();
    assert_eq!(pair.open, Position::new(2, 1));
    assert_eq!(pair.close, Position::new(2, 3));
}

#[test]
fn ignores_spaced_angle_comparisons_and_keeps_adjacent_angles() {
    let lines = lines(&[
        "a < b && c > d",
        "a <b && c>d",
        "let x = a -> b;",
        "let x = a => b;",
        "<T>",
        "< T >",
    ]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_enclosing(&local, Position::new(0, 4)).unwrap(), None);
    let pair = find_enclosing(&local, Position::new(1, 4))
        .unwrap()
        .unwrap();
    assert_eq!(pair.family, Family::ANGLES);
    assert_eq!(pair.open, Position::new(1, 2));
    assert_eq!(pair.close, Position::new(1, 9));
    assert_eq!(find_enclosing(&local, Position::new(2, 11)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(3, 11)).unwrap(), None);
    assert_eq!(
        find_enclosing(&local, Position::new(4, 1)).unwrap(),
        Some(Pair {
            family: Family::ANGLES,
            open: Position::new(4, 0),
            close: Position::new(4, 2),
        })
    );
    assert_eq!(find_enclosing(&local, Position::new(5, 2)).unwrap(), None);
}

#[test]
fn skips_apostrophes_between_word_scalars_in_quotes() {
    let lines = lines(&["\"don't\" \"won't\""]);
    let local = LocalLines::new(&lines, 0);
    let first = Some(Pair {
        family: Family::DOUBLE_QUOTES,
        open: Position::new(0, 0),
        close: Position::new(0, 6),
    });
    let second = Some(Pair {
        family: Family::DOUBLE_QUOTES,
        open: Position::new(0, 8),
        close: Position::new(0, 14),
    });
    assert_eq!(find_enclosing(&local, Position::new(0, 3)).unwrap(), first);
    assert_eq!(find_enclosing(&local, Position::new(0, 7)).unwrap(), None);
    assert_eq!(
        find_enclosing(&local, Position::new(0, 10)).unwrap(),
        second
    );
}

#[test]
fn treats_trailing_apostrophes_and_lifetimes_as_single_quote_tokens() {
    let lines = lines(&["users' 'more", "users'", "let x = &'a str;"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        find_enclosing(&local, Position::new(0, 6)).unwrap(),
        Some(Pair {
            family: Family::SINGLE_QUOTES,
            open: Position::new(0, 5),
            close: Position::new(0, 7),
        })
    );
    assert_eq!(find_enclosing(&local, Position::new(1, 2)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(2, 10)).unwrap(), None);
}

#[test]
fn backslashes_do_not_escape_delimiters() {
    let lines = lines(&[r"(\)", r#"("a\")"#]);
    let local = LocalLines::new(&lines, 0);
    let parens = find_enclosing(&local, Position::new(0, 1))
        .unwrap()
        .unwrap();
    assert_eq!(parens.family, Family::PARENS);
    assert_eq!(parens.open, Position::new(0, 0));
    assert_eq!(parens.close, Position::new(0, 2));
    assert_eq!(
        find_enclosing(&local, Position::new(1, 2)).unwrap(),
        Some(Pair {
            family: Family::DOUBLE_QUOTES,
            open: Position::new(1, 1),
            close: Position::new(1, 4),
        })
    );
}

#[test]
fn searches_only_the_cursor_line_for_normal_pairs() {
    let lines = lines(&["(a", "b)"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(find_enclosing(&local, Position::new(0, 1)).unwrap(), None);
    assert_eq!(find_enclosing(&local, Position::new(1, 0)).unwrap(), None);
}

#[test]
fn uses_utf8_byte_columns_and_rejects_positions_inside_a_scalar() {
    let lines = lines(&["(café)"]);
    let local = LocalLines::new(&lines, 0);
    let pair = Some(Pair {
        family: Family::PARENS,
        open: Position::new(0, 0),
        close: Position::new(0, 6),
    });
    assert_eq!(find_enclosing(&local, Position::new(0, 4)).unwrap(), pair);
    assert_eq!(
        find_enclosing(&local, Position::new(0, 5)),
        Err(TargetError::InvalidPosition)
    );
}
