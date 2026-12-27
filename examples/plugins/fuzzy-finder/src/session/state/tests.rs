use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::INVALID_PARAMS;

use crate::adapter::Framing;
use crate::display::{self, ListState, StatusInfo, MAX_STATUS_BYTES};

use super::{MoveDirection, Paint, SessionState};

fn attached(height: u32) -> SessionState {
    let mut state = SessionState::new(Framing::Nul);
    state.attach(7, height);
    state
}

fn chunk(paths: &[&str]) -> String {
    let mut output = String::new();
    for path in paths {
        output.push_str(path);
        output.push('\0');
    }
    output
}

fn feed(state: &mut SessionState, paths: &[&str]) {
    state.handle_output(true, &chunk(paths), false);
}

fn step_filter(state: &mut SessionState) -> Option<Paint> {
    let stats = state.advance_filter()?;
    if stats.results_changed {
        return Some(state.results_paint());
    }
    (!stats.has_more).then(|| state.completed_filter_paint())
}

fn drain_filter(state: &mut SessionState) -> Option<Paint> {
    let mut last = None;
    while state.has_filter_work() {
        last = step_filter(state);
    }
    last
}

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("file{index:02}")).collect()
}

#[test]
fn initial_status_loads_before_any_rows_arrive() {
    let state = attached(12);
    let paint = state.initial();
    assert_eq!(paint.title, "Find Files: ");
    assert!(paint.status.starts_with("0 matches | 0/0 | loading"));
    assert_eq!(paint.selected, 0);
    assert_eq!(paint.scroll, 0);
    assert_eq!(paint.lines, Some(Vec::new()));
}

#[test]
fn accepted_candidates_publish_rows_and_then_complete() {
    let mut state = attached(8);
    feed(&mut state, &["beta", "alpha"]);
    let paint = drain_filter(&mut state).expect("filter publish");
    assert_eq!(
        paint.lines,
        Some(vec!["beta".to_string(), "alpha".to_string()])
    );
    assert!(paint.status.contains("2 matches"));
    assert!(paint.status.contains("1/2"));
    assert!(paint.status.contains("partial"));
    let complete = state.mark_complete();
    assert!(complete.status.contains("complete"));
    assert_eq!(state.accept_target().as_deref(), Some("$WORKSPACE/beta"));
}

#[test]
fn unchanged_filter_slices_wait_for_new_results_or_completion() {
    let mut state = attached(12);
    let paths: Vec<String> = (0..1500).map(|index| format!("file{index:04}")).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    feed(&mut state, &refs);
    for _ in 0..4 {
        assert!(step_filter(&mut state).is_some());
    }
    assert!(step_filter(&mut state).is_none());
    assert!(step_filter(&mut state).is_some());
}

#[test]
fn empty_filter_completion_clears_rows() {
    let mut state = attached(8);
    feed(&mut state, &["alpha"]);
    drain_filter(&mut state);
    state.mark_complete();

    let edit = state.handle_text("z").expect("query edit paint");
    assert_eq!(edit.lines, Some(Vec::new()));
    let completed = drain_filter(&mut state).expect("completion paint");
    assert_eq!(completed.lines, Some(Vec::new()));
    assert!(completed.status.contains("0 matches"));
    assert!(completed.status.contains("complete"));
}

#[test]
fn query_edit_hides_old_rows_in_the_same_paint() {
    let mut state = attached(8);
    feed(&mut state, &["alpha", "beta"]);
    drain_filter(&mut state);
    state.mark_complete();

    let edit = state.handle_text("b").expect("query edit paint");
    assert_eq!(edit.lines, Some(Vec::new()));
    assert_eq!(edit.selected, 0);
    assert_eq!(edit.scroll, 0);
    assert!(edit.title.ends_with('b'));
    assert!(edit.status.contains("loading"));
    assert_eq!(state.accept_target(), None);

    let filtered = drain_filter(&mut state).expect("refilter paint");
    assert_eq!(filtered.lines, Some(vec!["beta".to_string()]));
    assert!(filtered.status.contains("complete"));
    assert_eq!(state.accept_target().as_deref(), Some("$WORKSPACE/beta"));
}

#[test]
fn query_cap_ignores_extra_input_and_reports_one_notice() {
    let mut state = attached(8);
    let full = "a".repeat(1024);
    let first = state.handle_text(&full).expect("query paint");
    assert_eq!(first.lines, Some(Vec::new()));
    assert!(!first.status.contains("query limit reached"));

    let overflow = state.handle_text("b").expect("limit paint");
    assert!(overflow.lines.is_none());
    assert!(overflow.status.contains("query limit reached"));
    assert!(state.handle_text("c").is_none());

    let edited = state.handle_backspace().expect("backspace paint");
    assert_eq!(edited.lines, Some(Vec::new()));
    assert!(!edited.status.contains("query limit reached"));
}

#[test]
fn selection_moves_without_resending_rows_and_clamps() {
    let mut state = attached(7);
    let paths = numbered(12);
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    feed(&mut state, &refs);
    drain_filter(&mut state);
    state.mark_complete();

    let page = state.move_selection(MoveDirection::PageDown);
    assert!(page.lines.is_none());
    assert_eq!(page.selected, 5);
    assert_eq!(page.scroll, 1);
    for _ in 0..30 {
        state.move_selection(MoveDirection::Down);
    }
    let bottom = state.move_selection(MoveDirection::Down);
    assert_eq!(bottom.selected, 11);
    assert_eq!(bottom.scroll, 7);
    let cleared = state.handle_clear_query();
    assert!(cleared.is_none());
    let edit = state.handle_text("x").expect("edit paint");
    assert_eq!(edit.lines, Some(Vec::new()));
    assert_eq!(edit.selected, 0);
    assert_eq!(edit.scroll, 0);
    assert_eq!(drain_filter(&mut state).unwrap().selected, 0);
}

#[test]
fn stream_end_flushes_the_last_record_and_truncation() {
    let mut state = attached(8);
    assert!(state.handle_output(true, "src/main.rs", false).is_none());
    assert!(!state.has_filter_work());
    assert!(state.finish_stream().is_none());
    let paint = drain_filter(&mut state).expect("final record paint");
    assert_eq!(paint.lines, Some(vec!["src/main.rs".to_string()]));

    let truncated = state
        .handle_output(true, "one\0", true)
        .expect("truncation paint");
    assert!(truncated.status.contains("truncated"));
    assert!(state.finish_stream().is_none());
    let later = drain_filter(&mut state).unwrap();
    assert!(later.status.contains("truncated"));
}

#[test]
fn stderr_is_ignored_and_oversized_records_flag_truncation() {
    let mut state = attached(8);
    assert!(state.handle_output(false, "hidden\0", false).is_none());
    assert!(!state.has_filter_work());
    assert!(!state.has_candidates());

    let oversized = format!("{}\0", "a".repeat(4097));
    let paint = state
        .handle_output(true, &oversized, false)
        .expect("overflow paint");
    assert!(paint.status.contains("truncated"));
}

#[test]
fn failures_keep_candidates_and_mark_the_list_incomplete() {
    let mut state = attached(8);
    feed(&mut state, &["alpha"]);
    drain_filter(&mut state);
    let paint = state.mark_incomplete(Some("listing failed".to_string()));
    assert!(paint.status.contains("incomplete"));
    assert!(paint.status.contains("listing failed"));
    assert_eq!(state.accept_target().as_deref(), Some("$WORKSPACE/alpha"));

    let error = Error {
        code: INVALID_PARAMS,
        message: "bad\nopen\u{1b}[31m".to_string(),
        capability: None,
    };
    let failed = state.action_failed("open failed: ", &error);
    assert!(failed.status.contains("incomplete"));
    assert!(failed.status.contains(r"open failed: bad\x0Aopen\x1B[31m"));
}

#[test]
fn display_status_metadata_stays_consistent() {
    let info = StatusInfo {
        matches: 0,
        shown: 0,
        selected: None,
        state: ListState::Loading,
        truncated: false,
        notice: None,
    };
    assert!(display::status(&info).len() <= MAX_STATUS_BYTES);
    assert_eq!(ListState::Loading.label(), "loading");
}
