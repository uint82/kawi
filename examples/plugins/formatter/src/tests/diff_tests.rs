use std::time::Duration;

use kawi_plugin_sdk::types::Edit;

use crate::diff::{edits, edits_with_timeout};

type Summary = (u32, u32, u32, u32, String);

fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> Summary {
    (start.0, start.1, end.0, end.1, text.to_string())
}

fn assert_edits(actual: Vec<Edit>, expected: Vec<Summary>) {
    let actual: Vec<Summary> = actual
        .into_iter()
        .map(|edit| {
            (
                edit.start.line,
                edit.start.byte_column,
                edit.end.line,
                edit.end.byte_column,
                edit.text,
            )
        })
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn identical_text_produces_no_edits() {
    assert!(edits("fn main() {}\n", "fn main() {}\n").is_empty());
}

#[test]
fn a_changed_middle_line_produces_one_replacement() {
    assert_edits(
        edits("a\nb\nc\n", "a\nB\nc\n"),
        vec![edit((1, 0), (2, 0), "B\n")],
    );
}

#[test]
fn an_inserted_line_uses_an_empty_original_range() {
    assert_edits(
        edits("a\nc\n", "a\nb\nc\n"),
        vec![edit((1, 0), (1, 0), "b\n")],
    );
}

#[test]
fn a_deleted_line_uses_empty_replacement_text() {
    assert_edits(edits("a\nb\nc\n", "a\nc\n"), vec![edit((1, 0), (2, 0), "")]);
}

#[test]
fn adding_a_final_newline_produces_an_edit() {
    assert_edits(edits("a", "a\n"), vec![edit((0, 0), (0, 1), "a\n")]);
}

#[test]
fn removing_a_final_newline_produces_an_edit() {
    assert_edits(edits("a\n", "a"), vec![edit((0, 0), (1, 0), "a")]);
}

#[test]
fn an_empty_buffer_maps_to_one_insertion() {
    assert_edits(
        edits("", "fn main() {\n}\n"),
        vec![edit((0, 0), (0, 0), "fn main() {\n}\n")],
    );
}

#[test]
fn an_all_changed_buffer_maps_to_one_replacement() {
    assert_edits(
        edits("a\nb\n", "x\ny\n"),
        vec![edit((0, 0), (2, 0), "x\ny\n")],
    );
}

#[test]
fn multibyte_lines_use_utf8_byte_columns() {
    assert_edits(edits("a\né", "a\nöx"), vec![edit((1, 0), (1, 2), "öx")]);
}

#[test]
fn formatter_line_endings_remain_byte_exact() {
    assert_edits(
        edits("a\r\nb\r\n", "a\r\nB\r\n"),
        vec![edit((1, 0), (2, 0), "B\r\n")],
    );
}

#[test]
fn an_expired_diff_deadline_falls_back_to_one_replacement() {
    assert_edits(
        edits_with_timeout("a\nb\nc\n", "a\nB\nC\n", Duration::ZERO),
        vec![edit((1, 0), (3, 0), "B\nC\n")],
    );
}
