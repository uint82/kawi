use std::time::Duration;

use super::{
    diff_lines, diff_lines_with_timeout, split_blob_lines, split_buffer_lines, Hunk, TextFailure,
};

#[test]
fn blob_split_matches_lf_crlf_and_trailing_rules() {
    assert_eq!(split_blob_lines("").unwrap(), Vec::<&str>::new());
    assert_eq!(split_blob_lines("\n").unwrap(), vec![""]);
    assert_eq!(split_blob_lines("a\nb\n").unwrap(), vec!["a", "b"]);
    assert_eq!(split_blob_lines("a\r\nb\r").unwrap(), vec!["a", "b"]);
    assert_eq!(split_blob_lines("\n\n").unwrap(), vec!["", ""]);
    assert_eq!(split_blob_lines("a\rb").unwrap(), vec!["a\rb"]);
}

#[test]
fn buffer_split_removes_line_endings_and_collapses_a_single_blank_line() {
    assert_eq!(split_buffer_lines("").unwrap(), Vec::<&str>::new());
    assert_eq!(split_buffer_lines("\n").unwrap(), Vec::<&str>::new());
    assert_eq!(split_buffer_lines("\n\n").unwrap(), vec!["", ""]);
    assert_eq!(split_buffer_lines("a\r\nb").unwrap(), vec!["a", "b"]);
    assert_eq!(split_buffer_lines("a\rb").unwrap(), vec!["a\rb"]);
    assert_eq!(split_buffer_lines("a\n\n").unwrap(), vec!["a", ""]);
}

#[test]
fn split_rejects_nul_oversized_baseline_replacement_and_control_is_allowed() {
    assert_eq!(split_buffer_lines("a\0b"), Err(TextFailure::Binary));
    assert_eq!(
        split_blob_lines("a\u{fffd}b"),
        Err(TextFailure::InvalidEncoding)
    );
    assert_eq!(
        split_buffer_lines("a\u{fffd}b").unwrap(),
        vec!["a\u{fffd}b"]
    );
    assert_eq!(split_buffer_lines("a\u{1}b").unwrap(), vec!["a\u{1}b"]);
    let oversized = "a".repeat(crate::limits::MAX_TEXT_BYTES + 1);
    assert_eq!(split_blob_lines(&oversized), Err(TextFailure::TooLarge));
}

#[test]
fn diff_groups_insertions_deletions_and_changes() {
    assert_eq!(
        diff_lines(&["a", "b"], &["a", "x", "b"]).unwrap(),
        vec![Hunk {
            start: 1,
            added: 1,
            removed: 0
        }]
    );
    assert_eq!(
        diff_lines(&["a", "b"], &["a"]).unwrap(),
        vec![Hunk {
            start: 1,
            added: 0,
            removed: 1
        }]
    );
    assert_eq!(
        diff_lines(&["a", "b"], &["a", "x", "y"]).unwrap(),
        vec![Hunk {
            start: 1,
            added: 2,
            removed: 1
        }]
    );
    assert!(diff_lines(&["a"], &["a"]).unwrap().is_empty());
}

#[test]
fn final_newline_only_difference_produces_no_hunks() {
    let baseline = split_blob_lines("a\n").unwrap();
    let buffer = split_buffer_lines("a").unwrap();
    assert!(diff_lines(&baseline, &buffer).unwrap().is_empty());
}

#[test]
fn an_expired_diff_deadline_is_rejected() {
    let result = diff_lines_with_timeout(&["a"], &["b"], Duration::ZERO);
    assert_eq!(result, Err(TextFailure::DiffTimeout));
}
