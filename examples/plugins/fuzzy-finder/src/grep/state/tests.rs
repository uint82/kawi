use kawi_plugin_sdk::types::Error;

use super::GrepState;
use crate::display::grep_row;
use crate::session::MoveDirection;

fn attached() -> GrepState {
    let mut state = GrepState::new();
    state.attach(7, 12);
    state
}

fn line(path: &str, line: u32, column: u32, text: &str) -> String {
    format!("{path}\0{line}\0{column}\0{text}\n")
}

#[test]
fn starts_idle_with_no_rows() {
    let state = attached();
    let paint = state.initial();
    assert_eq!(paint.title, "Grep: ");
    assert!(paint.status.starts_with("0 matches | 0/0 | idle"));
    assert_eq!(paint.lines, Some(Vec::new()));
    assert_eq!(state.generation(), 0);
    assert!(!state.wants_search());
    assert!(state.accept_target().is_none());
}

#[test]
fn query_edit_starts_a_new_generation_in_loading_state() {
    let mut state = attached();
    let paint = state.handle_text("needle").expect("query paint");
    assert_eq!(paint.title, "Grep: needle");
    assert!(paint.status.contains("loading"));
    assert_eq!(paint.lines, Some(Vec::new()));
    assert_eq!(state.generation(), 1);
    assert!(state.wants_search());
}

#[test]
fn results_paint_escaped_rows_and_accept_the_raw_match() {
    let mut state = attached();
    state.handle_text("hit");
    let input = line("dir/a:b\nc.rs", 2, 4, "hit\t\u{1b}");
    let paint = state
        .handle_output(true, &input, false)
        .expect("result paint");
    let expected = grep_row("dir/a:b\nc.rs", 2, 4, "hit\t\u{1b}");
    assert_eq!(paint.lines, Some(vec![expected]));
    assert!(paint.status.contains("1 matches"));
    assert!(paint.status.contains("1/1"));
    assert!(paint.status.contains("partial"));
    assert_eq!(paint.selected, 0);
    let accepted = state.accept_target().expect("accepted match");
    assert_eq!(accepted.path, "dir/a:b\nc.rs");
    assert_eq!(accepted.line, 2);
    assert_eq!(accepted.column, 4);
    assert_eq!(accepted.text, "hit\t\u{1b}");
}

#[test]
fn non_stdout_and_final_stream_flush_are_handled() {
    let mut state = attached();
    state.handle_text("x");
    assert!(state
        .handle_output(false, &line("a", 1, 1, "x"), false)
        .is_none());
    let partial = "a\x001\x001\x00x";
    assert!(state.handle_output(true, partial, false).is_none());
    let paint = state.finish_stream().expect("flushed row");
    assert_eq!(paint.lines, Some(vec![grep_row("a", 1, 1, "x")]));
}

#[test]
fn query_changes_clear_rows_and_generation() {
    let mut state = attached();
    state.handle_text("a");
    state.handle_output(true, &line("a.rs", 1, 1, "a"), false);
    let complete = state.mark_complete();
    assert!(complete.status.contains("complete"));
    let generation = state.generation();

    let edit = state.handle_text("b").expect("edit paint");
    assert_eq!(edit.lines, Some(Vec::new()));
    assert_eq!(state.generation(), generation + 1);
    assert!(state.accept_target().is_none());
    assert!(edit.status.contains("loading"));

    state.handle_output(true, &line("b.rs", 1, 1, "b"), false);
    state.handle_backspace();
    assert_eq!(state.generation(), generation + 2);
    assert!(state.wants_search());
    state.handle_output(true, &line("a.rs", 1, 1, "a"), false);
    let cleared = state.handle_clear_query().expect("clear paint");
    assert_eq!(cleared.lines, Some(Vec::new()));
    assert!(cleared.status.contains("idle"));
    assert!(!state.wants_search());
    assert!(state.accept_target().is_none());
    assert_eq!(state.generation(), generation + 3);
}

#[test]
fn query_limit_ignores_extra_input_without_restarting() {
    let mut state = attached();
    state.handle_text(&"a".repeat(1024));
    let generation = state.generation();
    let overflow = state.handle_text("b").expect("limit paint");
    assert_eq!(state.generation(), generation);
    assert!(overflow.status.contains("query limit reached"));
    assert!(state.handle_text("c").is_none());
    let cleared = state.handle_clear_query().expect("limit clear paint");
    assert!(!cleared.status.contains("query limit reached"));
    assert_eq!(state.generation(), generation + 1);
}

#[test]
fn selection_moves_and_clamps_over_results() {
    let mut state = attached();
    state.handle_text("row");
    let mut input = String::new();
    for index in 0..12 {
        input.push_str(&line(&format!("f{index:02}"), 1, 1, "row"));
    }
    state.handle_output(true, &input, false);
    let down = state.move_selection(MoveDirection::Down);
    assert!(down.lines.is_none());
    assert_eq!(down.selected, 1);
    let page = state.move_selection(MoveDirection::PageDown);
    assert_eq!(page.selected, 11);
    let up = state.move_selection(MoveDirection::Up);
    assert_eq!(up.selected, 10);
    assert!(state.move_selection(MoveDirection::PageUp).selected <= 1);
}

#[test]
fn truncation_flags_repaint_and_malformed_output_is_reported() {
    let mut state = attached();
    let query = state.handle_text("x").expect("query");
    assert!(!query.status.contains("truncated"));
    let host = state
        .handle_output(true, &line("a", 1, 1, "x"), true)
        .expect("host truncation paint");
    assert!(host.status.contains("truncated"));

    state.handle_text("y");
    let malformed = state
        .handle_output(true, "bad\0x\0y\0text\n", false)
        .expect("malformed paint");
    assert!(malformed.status.contains("truncated"));
    assert!(state.parser_flags().malformed);
}

#[test]
fn job_failure_keeps_rows_and_marks_incomplete() {
    let mut state = attached();
    state.handle_text("x");
    state.handle_output(true, &line("a", 1, 1, "x"), false);
    let failed = state.mark_incomplete(Some("search failed".to_string()));
    assert!(failed.status.contains("incomplete"));
    assert!(failed.status.contains("search failed"));
    assert_eq!(failed.lines, None);
    assert!(state.accept_target().is_some());
}

#[test]
fn action_notice_does_not_downgrade_a_complete_list() {
    let mut state = attached();
    state.handle_text("x");
    state.handle_output(true, &line("a", 1, 1, "x"), false);
    state.mark_complete();
    let notice = state.action_notice("match missing: ", "gone");
    assert!(notice.status.contains("complete"));
    assert!(notice.status.contains("match missing: gone"));

    state.handle_text("y");
    let error = Error {
        code: 1,
        message: "bad\nopen".to_string(),
        capability: None,
    };
    let failed = state.action_failed("open failed: ", &error);
    assert!(failed.status.contains("incomplete"));
    assert!(failed.status.contains(r"open failed: bad\x0Aopen"));
}

#[test]
fn marks_prefix_rows_and_report_the_mark_count() {
    let mut state = attached();
    state.handle_text("hit");
    let input = line("a", 1, 1, "hit") + &line("b", 2, 1, "hit");
    state.handle_output(true, &input, false);
    let paint = state.toggle_mark().expect("mark paint");
    assert_eq!(
        paint.lines.unwrap()[0],
        format!("* {}", grep_row("a", 1, 1, "hit"))
    );
    assert!(paint.status.contains("1 marked"));
    assert_eq!(state.marked_targets().len(), 1);
    assert_eq!(state.all_targets().len(), 2);
}

#[test]
fn query_edits_clear_marks() {
    let mut state = attached();
    state.handle_text("hit");
    state.handle_output(true, &line("a", 1, 1, "hit"), false);
    state.toggle_mark().expect("mark");
    let paint = state.handle_text("x").expect("query paint");
    assert!(!state.has_marks());
    assert!(!paint.status.contains("marked"));
}

#[test]
fn replace_all_requires_a_complete_untruncated_result() {
    let mut state = attached();
    state.handle_text("hit");
    assert_eq!(
        state.replace_all_block_reason(),
        Some("search is not complete")
    );
    state.handle_output(true, &line("a", 1, 1, "hit"), true);
    state.mark_complete();
    assert_eq!(
        state.replace_all_block_reason(),
        Some("search results are truncated")
    );
    state.handle_text("new");
    state.handle_output(true, &line("a", 1, 1, "new"), false);
    state.mark_complete();
    assert_eq!(state.replace_all_block_reason(), None);
}
