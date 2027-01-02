use kawi_plugin_sdk::types::Edit;

use super::{build_line_edits, group_targets, LineTarget, ReplaceScope};
use crate::grep::AcceptedMatch;

fn target(line: u32, text: &str, column: u32) -> AcceptedMatch {
    AcceptedMatch {
        path: "src/lib.rs".to_string(),
        line,
        column,
        text: text.to_string(),
    }
}

fn line_target(line: u32, text: &str, columns: &[u32]) -> LineTarget {
    LineTarget {
        line,
        text: text.to_string(),
        columns: columns.to_vec(),
        conflict: false,
    }
}

fn edit(line: u32, start: u32, end: u32, text: &str) -> (u32, u32, u32, String) {
    (line, start, end, text.to_string())
}

fn parts(edits: Vec<Edit>) -> Vec<(u32, u32, u32, String)> {
    edits
        .into_iter()
        .map(|edit| {
            assert_eq!(edit.start.line, edit.end.line);
            (
                edit.start.line,
                edit.start.byte_column,
                edit.end.byte_column,
                edit.text,
            )
        })
        .collect()
}

fn error(result: Result<Vec<Edit>, &'static str>) -> &'static str {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(reason) => reason,
    }
}

#[test]
fn groups_files_and_deduplicates_line_columns() {
    let mut second = target(2, "beta", 1);
    second.path = "src/b.rs".to_string();
    let files = group_targets(vec![
        target(2, "beta", 1),
        second,
        target(1, "alpha", 1),
        target(2, "beta", 1),
        target(1, "alpha", 7),
    ]);
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].path, "src/lib.rs");
    assert_eq!(files[0].lines.len(), 2);
    assert_eq!(files[0].lines[0].line, 1);
    assert_eq!(files[0].lines[0].columns, vec![1, 7]);
    assert_eq!(files[0].lines[1].line, 2);
    assert_eq!(files[1].path, "src/b.rs");
}

#[test]
fn conflicting_text_for_one_line_is_rejected() {
    let files = group_targets(vec![target(1, "alpha", 1), target(1, "changed", 1)]);
    assert!(files[0].lines[0].conflict);
    assert_eq!(
        error(build_line_edits(
            &files[0].lines[0],
            "changed",
            "alpha",
            "x",
            ReplaceScope::Selected
        )),
        "match changed"
    );
}

#[test]
fn selected_scope_replaces_each_reported_match_once() {
    let target = line_target(2, "foo foo", &[1, 5]);
    let edits = build_line_edits(&target, "foo foo", "foo", "bar", ReplaceScope::Selected).unwrap();
    assert_eq!(
        parts(edits),
        vec![edit(1, 0, 3, "bar"), edit(1, 4, 7, "bar")]
    );
}

#[test]
fn selected_scope_uses_byte_columns_for_unicode() {
    let target = line_target(1, "é foo é foo", &[4, 11]);
    let edits =
        build_line_edits(&target, "é foo é foo", "foo", "x", ReplaceScope::Selected).unwrap();
    assert_eq!(parts(edits), vec![edit(0, 3, 6, "x"), edit(0, 10, 13, "x")]);
}

#[test]
fn selected_scope_rejects_overlapping_matches() {
    let target = line_target(1, "aaa", &[1, 2]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "aaa",
            "aa",
            "x",
            ReplaceScope::Selected
        )),
        "overlapping matches"
    );
}

#[test]
fn selected_scope_rejects_a_line_whose_text_moved() {
    let target = line_target(1, "foo", &[1]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "foo moved",
            "foo",
            "x",
            ReplaceScope::Selected
        )),
        "match changed"
    );
}

#[test]
fn selected_scope_rejects_an_empty_query() {
    let target = line_target(1, "foo", &[1]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "foo",
            "",
            "x",
            ReplaceScope::Selected
        )),
        "match changed"
    );
}

#[test]
fn all_scope_rejects_a_zero_column() {
    let target = line_target(1, "foo", &[0]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "foo",
            "foo",
            "x",
            ReplaceScope::All
        )),
        "match changed"
    );
}

#[test]
fn selected_scope_rejects_a_column_inside_a_character() {
    let target = line_target(1, "é foo", &[2]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "é foo",
            "foo",
            "x",
            ReplaceScope::Selected
        )),
        "match changed"
    );
}

#[test]
fn targets_without_columns_are_rejected() {
    let target = line_target(1, "foo", &[]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "foo",
            "foo",
            "x",
            ReplaceScope::Selected
        )),
        "match changed"
    );
}

#[test]
fn all_scope_replaces_every_occurrence_on_the_line() {
    let target = line_target(1, "foo foo", &[5]);
    let edits = build_line_edits(&target, "foo foo", "foo", "", ReplaceScope::All).unwrap();
    assert_eq!(parts(edits), vec![edit(0, 0, 3, ""), edit(0, 4, 7, "")]);
}

#[test]
fn all_scope_rejects_a_regex_like_query_that_is_not_literal_at_the_column() {
    let target = line_target(1, "abc", &[1]);
    assert_eq!(
        error(build_line_edits(
            &target,
            "abc",
            "a|b",
            "x",
            ReplaceScope::All
        )),
        "match changed"
    );
}
