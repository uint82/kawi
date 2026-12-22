use super::*;
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn preview_result(total_lines: usize, focus_line: usize) -> PreviewFile {
    PreviewFile {
        id: 1,
        path: PathBuf::from("file.unknown"),
        text: Some(Rope::new()),
        lines: vec!["line".to_string(); total_lines],
        first_line: 0,
        total_lines,
        focus_line,
        error: None,
    }
}

fn visible_state(height: usize, total_lines: usize, focus_line: usize) -> PreviewState {
    let mut state = PreviewState::default();
    state.set_view_height(height);
    state.apply_preview(preview_result(total_lines, focus_line));
    state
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
