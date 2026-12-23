use super::*;
use kawi_syntax::SyntaxHighlight;
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn preview_slice(
    first_line: usize,
    loaded_lines: usize,
    total_lines: usize,
    focus_line: usize,
) -> PreviewFile {
    PreviewFile {
        id: 1,
        path: PathBuf::from("file.unknown"),
        text: Some(Rope::new()),
        lines: vec!["line".to_string(); loaded_lines],
        first_line,
        total_lines,
        focus_line,
        error: None,
    }
}

fn visible_file_state(height: usize, file: PreviewFile) -> PreviewState {
    let mut state = PreviewState::default();
    state.set_view_height(height);
    state.apply_preview(file, Instant::now());
    state
}

fn wide_slice(
    lines: Vec<&str>,
    first_line: usize,
    total_lines: usize,
    focus_line: usize,
) -> PreviewFile {
    let mut file = preview_slice(first_line, lines.len(), total_lines, focus_line);
    file.lines = lines.into_iter().map(str::to_string).collect();
    file
}

fn horizontally_scrolled_state() -> PreviewState {
    let mut state = visible_file_state(5, wide_slice(vec!["0123456789abcdefghij"], 0, 100, 0));
    state.set_view_width(4, 4);
    state.scroll_horizontal(6, false);
    state
}

fn visible_state(height: usize, total_lines: usize, focus_line: usize) -> PreviewState {
    visible_file_state(
        height,
        preview_slice(0, total_lines, total_lines, focus_line),
    )
}

#[test]
fn content_centers_the_focus_line_when_the_preview_is_visible() {
    let state = visible_state(20, 100, 50);
    assert_eq!(state.top_line(), 40);
}

#[test]
fn showing_a_hidden_preview_centers_the_current_focus_line() {
    let mut state = visible_state(0, 100, 50);
    assert_eq!(state.top_line(), 0);
    state.set_view_height(20);
    assert_eq!(state.top_line(), 40);
}

#[test]
fn resizing_the_preview_clamps_the_top_line() {
    let mut state = visible_state(20, 100, 50);
    state.set_view_height(90);
    assert_eq!(state.top_line(), 10);
}

#[test]
fn scheduling_a_new_target_resets_the_preview_top() {
    let mut state = visible_state(20, 100, 50);
    state.schedule(Path::new("other.unknown"), None, 0, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn preview_menu_exposes_the_view_top_line() {
    let state = visible_state(20, 100, 50);
    let menu = crate::app::preview::preview_menu(&state, 8, false).expect("menu");
    assert_eq!(menu.top_line, 40);
}

#[test]
fn scrolling_down_moves_the_preview_top_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(3, Instant::now());
    assert_eq!(state.top_line(), 43);
}

#[test]
fn scrolling_up_moves_the_preview_top_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(-3, Instant::now());
    assert_eq!(state.top_line(), 37);
}

#[test]
fn scrolling_clamps_at_the_first_file_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(-100, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn scrolling_clamps_at_the_last_file_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(100, Instant::now());
    assert_eq!(state.top_line(), 80);
}

#[test]
fn scrolling_clamps_to_the_loaded_slice_start() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.scroll_view(-100, Instant::now());
    assert_eq!(state.top_line(), 30);
}

#[test]
fn scrolling_clamps_to_the_loaded_slice_end() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.scroll_view(100, Instant::now());
    assert_eq!(state.top_line(), 50);
}

#[test]
fn scrolling_keeps_the_focus_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(3, Instant::now());
    assert_eq!(state.focus_line(), Some(50));
}

#[test]
fn a_short_file_ignores_scrolling() {
    let mut state = visible_state(20, 10, 5);
    state.scroll_view(100, Instant::now());
    assert_eq!(state.top_line(), 0);
    state.scroll_view(-100, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn a_hidden_preview_ignores_scrolling() {
    let mut state = visible_state(0, 100, 50);
    state.scroll_view(3, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn a_loading_preview_ignores_scrolling() {
    let mut state = PreviewState::default();
    state.set_view_height(20);
    state.loading.show();
    state.scroll_view(3, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn an_error_preview_ignores_scrolling() {
    let mut state = PreviewState::default();
    state.set_view_height(20);
    state.status = Some("error".to_string());
    state.scroll_view(3, Instant::now());
    assert_eq!(state.top_line(), 0);
}

#[test]
fn scrolling_near_a_loaded_edge_schedules_a_refill() {
    let mut state = visible_file_state(20, preview_slice(0, 40, 100, 10));
    state.scroll_view(100, Instant::now());
    assert_eq!(state.top_line(), 20);
    assert!(state.deadline().is_some());
}

#[test]
fn scrolling_near_the_loaded_slice_start_schedules_a_refill() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.scroll_view(-100, Instant::now());
    assert_eq!(state.top_line(), 30);
    assert!(state.deadline().is_some());
}

#[test]
fn scrolling_at_a_file_edge_does_not_schedule_a_refill() {
    let mut state = visible_state(20, 100, 50);
    let now = Instant::now();
    state.scroll_view(100, now);
    assert_eq!(state.top_line(), 80);
    assert!(state.deadline().is_none());
    state.scroll_view(-100, now);
    assert_eq!(state.top_line(), 0);
    assert!(state.deadline().is_none());
}

#[test]
fn scrolling_clamps_at_the_loaded_slice_edge_while_a_refill_is_pending() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    let now = Instant::now();
    state.scroll_view(100, now);
    let deadline = state.deadline();
    assert_eq!(state.top_line(), 50);
    assert!(deadline.is_some());
    state.scroll_view(100, now);
    assert_eq!(state.top_line(), 50);
    assert_eq!(state.deadline(), deadline);
}

#[test]
fn a_refill_result_preserves_the_top_and_replaces_the_loaded_slice() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.apply_preview(preview_slice(10, 80, 100, 50), Instant::now());
    assert_eq!(state.top_line(), 40);
    assert_eq!(state.first_line(), 10);
    assert_eq!(state.lines().len(), 80);
    assert_eq!(state.focus_line(), Some(50));
}

#[test]
fn a_refill_result_clamps_and_schedules_another_refill_when_the_view_is_outside() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.apply_preview(preview_slice(60, 20, 100, 50), Instant::now());
    assert_eq!(state.top_line(), 60);
    assert_eq!(state.first_line(), 60);
    assert!(state.deadline().is_some());
}

#[test]
fn a_stale_refill_result_after_a_target_change_is_ignored() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    let now = Instant::now();
    state.request = Some(2);
    state.schedule(Path::new("other.unknown"), None, 0, now);
    let mut stale = preview_slice(10, 20, 100, 0);
    stale.id = 2;
    let changed = state.handle_preview_result(stale, now);
    assert!(!changed);
    assert!(state.lines().is_empty());
    assert_eq!(state.top_line(), 0);
    assert!(state.request.is_none());
}

#[test]
fn syntax_spans_survive_a_same_file_refill() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    let span = SyntaxSpan {
        row: 0,
        start: 0,
        end: 1,
        highlight: SyntaxHighlight(0),
    };
    state.entry.as_mut().expect("entry").syntax = vec![span];
    state.apply_preview(preview_slice(10, 80, 100, 50), Instant::now());
    assert_eq!(state.syntax(), &[span]);
}

#[test]
fn syntax_spans_are_cleared_when_switching_files() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.entry.as_mut().expect("entry").syntax = vec![SyntaxSpan {
        row: 0,
        start: 0,
        end: 1,
        highlight: SyntaxHighlight(0),
    }];
    let mut other = preview_slice(10, 80, 100, 50);
    other.path = PathBuf::from("other.rs");
    state.apply_preview(other, Instant::now());
    assert!(state.syntax().is_empty());
}

#[test]
fn initial_requests_anchor_at_the_focus_line() {
    let state = PreviewState::default();
    assert_eq!(state.request_anchor(42), 42);
}

#[test]
fn refill_requests_anchor_at_the_viewport_center() {
    let state = visible_state(20, 100, 50);
    assert_eq!(state.request_anchor(42), 50);
}

#[test]
fn refill_requests_clamp_the_anchor_to_the_last_file_line() {
    let state = visible_state(20, 5, 0);
    assert_eq!(state.request_anchor(0), 4);
}

#[test]
fn refill_requests_use_the_viewport_center_and_keep_the_focus_line() {
    let (wake, _) = mpsc::channel();
    let mut state = PreviewState::new(PathBuf::new(), wake);
    state.set_view_height(20);
    let text = (0..3_000)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let now = Instant::now();
    state.schedule(Path::new("long.txt"), Some(Rope::from_str(&text)), 50, now);
    state.tick(now + PREVIEW_DEBOUNCE);
    wait_for_preview(&mut state, |state| !state.lines().is_empty());
    assert_eq!(state.first_line(), 0);
    state.scroll_view(2_000, Instant::now());
    assert_eq!(state.top_line(), 1_031);
    state.tick(Instant::now() + PREVIEW_DEBOUNCE);
    wait_for_preview(&mut state, |state| state.first_line() > 0);
    assert_eq!(state.first_line(), 41);
    assert_eq!(state.top_line(), 1_031);
    assert_eq!(state.focus_line(), Some(50));
}

fn wait_for_preview(state: &mut PreviewState, done: impl Fn(&PreviewState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        state.poll(Instant::now());
        if done(state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("preview did not load");
}

#[test]
fn horizontal_scrolling_moves_left_and_clamps_to_the_widest_loaded_line() {
    let mut state = visible_file_state(5, wide_slice(vec!["0123456789"], 0, 100, 0));
    state.set_view_width(4, 4);
    state.scroll_horizontal(3, false);
    assert_eq!(state.left(), 3);
    state.scroll_horizontal(100, false);
    assert_eq!(state.left(), 6);
    state.scroll_horizontal(-100, false);
    assert_eq!(state.left(), 0);
}

#[test]
fn horizontal_page_steps_use_the_preview_text_width() {
    let mut state = horizontally_scrolled_state();
    state.scroll_horizontal(6, true);
    assert_eq!(state.left(), 10);
    state.scroll_horizontal(6, true);
    assert_eq!(state.left(), 14);
}

#[test]
fn narrow_lines_keep_left_at_zero() {
    let mut state = visible_file_state(5, wide_slice(vec!["abc"], 0, 100, 0));
    state.set_view_width(4, 4);
    state.scroll_horizontal(6, false);
    assert_eq!(state.left(), 0);
}

#[test]
fn scheduling_a_new_target_resets_left() {
    let mut state = horizontally_scrolled_state();
    state.schedule(Path::new("other.unknown"), None, 0, Instant::now());
    assert_eq!(state.left(), 0);
}

#[test]
fn clearing_the_preview_resets_left() {
    let mut state = horizontally_scrolled_state();
    state.clear();
    assert_eq!(state.left(), 0);
}

#[test]
fn a_refill_preserves_left_within_the_new_bound() {
    let mut state = horizontally_scrolled_state();
    state.apply_preview(
        wide_slice(vec!["0123456789abcdefghij"], 0, 100, 10),
        Instant::now(),
    );
    assert_eq!(state.left(), 6);
    assert_eq!(state.focus_line(), Some(10));
}

#[test]
fn a_refill_clamps_left_to_the_new_loaded_lines() {
    let mut state = horizontally_scrolled_state();
    state.apply_preview(wide_slice(vec!["abcdef"], 0, 100, 0), Instant::now());
    assert_eq!(state.left(), 2);
}

#[test]
fn resizing_the_preview_width_clamps_left() {
    let mut state = horizontally_scrolled_state();
    state.scroll_horizontal(100, false);
    state.set_view_width(8, 4);
    assert_eq!(state.left(), 12);
}

#[test]
fn vertical_scrolling_preserves_left() {
    let mut state = horizontally_scrolled_state();
    state.scroll_view(3, Instant::now());
    assert_eq!(state.left(), 6);
}

#[test]
fn horizontal_scrolling_never_schedules_a_refill() {
    let mut state = horizontally_scrolled_state();
    assert!(state.deadline().is_none());
    state.scroll_horizontal(6, false);
    assert_eq!(state.left(), 12);
    assert!(state.deadline().is_none());
}

#[test]
fn a_hidden_preview_ignores_horizontal_scrolling() {
    let mut state = horizontally_scrolled_state();
    state.set_view_height(0);
    state.scroll_horizontal(6, false);
    assert_eq!(state.left(), 0);
}

#[test]
fn showing_a_hidden_preview_restarts_from_column_zero() {
    let mut state = horizontally_scrolled_state();
    state.set_view_height(0);
    state.set_view_height(5);
    assert_eq!(state.left(), 0);
    state.scroll_horizontal(6, false);
    assert_eq!(state.left(), 6);
}

#[test]
fn preview_menu_exposes_left() {
    let state = horizontally_scrolled_state();
    let menu = crate::app::preview::preview_menu(&state, 4, false).expect("menu");
    assert_eq!(menu.left, 6);
}
