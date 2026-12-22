use super::*;
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::time::Instant;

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
    state.apply_preview(file);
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
    state.scroll_view(3);
    assert_eq!(state.top_line(), 43);
}

#[test]
fn scrolling_up_moves_the_preview_top_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(-3);
    assert_eq!(state.top_line(), 37);
}

#[test]
fn scrolling_clamps_at_the_first_file_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(-100);
    assert_eq!(state.top_line(), 0);
}

#[test]
fn scrolling_clamps_at_the_last_file_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(100);
    assert_eq!(state.top_line(), 80);
}

#[test]
fn scrolling_clamps_to_the_loaded_slice_start() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.scroll_view(-100);
    assert_eq!(state.top_line(), 30);
}

#[test]
fn scrolling_clamps_to_the_loaded_slice_end() {
    let mut state = visible_file_state(20, preview_slice(30, 40, 100, 50));
    state.scroll_view(100);
    assert_eq!(state.top_line(), 50);
}

#[test]
fn scrolling_keeps_the_focus_line() {
    let mut state = visible_state(20, 100, 50);
    state.scroll_view(3);
    assert_eq!(state.focus_line(), Some(50));
}

#[test]
fn a_short_file_ignores_scrolling() {
    let mut state = visible_state(20, 10, 5);
    state.scroll_view(100);
    assert_eq!(state.top_line(), 0);
    state.scroll_view(-100);
    assert_eq!(state.top_line(), 0);
}

#[test]
fn a_hidden_preview_ignores_scrolling() {
    let mut state = visible_state(0, 100, 50);
    state.scroll_view(3);
    assert_eq!(state.top_line(), 0);
}

#[test]
fn a_loading_preview_ignores_scrolling() {
    let mut state = PreviewState::default();
    state.set_view_height(20);
    state.loading = true;
    state.scroll_view(3);
    assert_eq!(state.top_line(), 0);
}

#[test]
fn an_error_preview_ignores_scrolling() {
    let mut state = PreviewState::default();
    state.set_view_height(20);
    state.status = Some("error".to_string());
    state.scroll_view(3);
    assert_eq!(state.top_line(), 0);
}
