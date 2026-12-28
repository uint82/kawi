use super::*;

mod visual;

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

fn target(start: (usize, usize), end: (usize, usize)) -> Target {
    Target {
        start: Position::new(start.0, start.1),
        end: Position::new(end.0, end.1),
    }
}

#[test]
fn selects_ascii_letters_digits_and_underscore_as_one_word() {
    let lines = lines(&["foo_12 bar"]);
    let local = LocalLines::new(&lines, 0);
    for column in [0, 2, 5] {
        assert_eq!(
            word_target(&local, Position::new(0, column)).unwrap(),
            target((0, 0), (0, 6))
        );
    }
}

#[test]
fn separates_words_at_punctuation_and_whitespace() {
    let lines = lines(&["foo-bar.baz"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        word_target(&local, Position::new(0, 5)).unwrap(),
        target((0, 4), (0, 7))
    );
    assert_eq!(
        word_target(&local, Position::new(0, 10)).unwrap(),
        target((0, 8), (0, 11))
    );
}

#[test]
fn selects_unicode_alphanumeric_scalars_and_underscore() {
    let lines = lines(&["café_42 αβ"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        word_target(&local, Position::new(0, 3)).unwrap(),
        target((0, 0), (0, 8))
    );
    assert_eq!(
        word_target(&local, Position::new(0, 11)).unwrap(),
        target((0, 9), (0, 13))
    );
}

#[test]
fn rejects_cursors_not_on_a_word_scalar() {
    let lines = lines(&["foo bar", "", "x"]);
    let local = LocalLines::new(&lines, 0);
    for cursor in [
        Position::new(0, 3),
        Position::new(0, 7),
        Position::new(1, 0),
        Position::new(2, 1),
    ] {
        assert_eq!(word_target(&local, cursor), Err(TargetError::NoWord));
    }
}

#[test]
fn rejects_cursor_inside_a_multibyte_scalar() {
    let lines = lines(&["é"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        word_target(&local, Position::new(0, 1)),
        Err(TargetError::InvalidPosition)
    );
    assert_eq!(
        word_target(&local, Position::new(0, 2)),
        Err(TargetError::NoWord)
    );
}

#[test]
fn reports_missing_and_invalid_cursor_lines() {
    let lines = lines(&["abc"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        word_target(&local, Position::new(1, 0)),
        Err(TargetError::MissingLine)
    );
    assert_eq!(
        word_target(&local, Position::new(0, 4)),
        Err(TargetError::InvalidPosition)
    );
}

#[test]
fn does_not_cross_a_line_ending_for_words() {
    let lines = lines(&["alpha", "beta"]);
    let local = LocalLines::new(&lines, 0);
    assert_eq!(
        word_target(&local, Position::new(1, 1)).unwrap(),
        target((1, 0), (1, 4))
    );
    assert_eq!(
        word_target(&local, Position::new(0, 5)),
        Err(TargetError::NoWord)
    );
}

#[test]
fn supports_local_lines_with_a_nonzero_first_line() {
    let lines = lines(&["one", "two"]);
    let local = LocalLines::new(&lines, 1);
    assert_eq!(local.line(0), None);
    assert_eq!(local.line(1), Some("one"));
    assert_eq!(
        word_target(&local, Position::new(2, 1)).unwrap(),
        target((2, 0), (2, 3))
    );
}

#[test]
fn resolves_sparse_rows_by_line_number() {
    let rows = vec![(2, "two".to_string()), (8, "eight".to_string())];
    let local = LocalLines::from_sorted_rows(&rows);
    assert_eq!(local.line(1), None);
    assert_eq!(local.line(2), Some("two"));
    assert_eq!(local.line(5), None);
    assert_eq!(local.line(8), Some("eight"));
}
