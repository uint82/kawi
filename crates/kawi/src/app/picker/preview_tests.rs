use super::test_support::*;
use crate::mouse::{WHEEL_COLUMNS, WHEEL_LINES};
use crate::test_support::temp_dir;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use kawi_tui::text::line_number_gutter_width;

#[test]
fn wheel_over_preview_scrolls_the_preview_without_changing_results() {
    let root = temp_dir("picker_preview_wheel");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51), row("other.txt", 1)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    let before = preview_top(&app);
    let key = app.picker_preview_key.clone();
    let before_cursor = cursor(&app);
    scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    assert_eq!(preview_top(&app), before + WHEEL_LINES.unsigned_abs());
    assert_eq!(selected(&app), Some(0));
    assert_eq!(result_view_top(&app), 0);
    assert_eq!(cursor(&app), before_cursor);
    assert_eq!(app.picker_preview_key, key);
    assert!(app
        .picker_preview
        .as_ref()
        .expect("preview")
        .deadline()
        .is_none());
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_a_long_preview_refills_near_the_loaded_edge() {
    let root = temp_dir("picker_preview_refill");
    write_lines(&root, "long.txt", 2_500);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    for _ in 0..400 {
        scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    }
    let before = preview_top(&app);
    assert!(app
        .picker_preview
        .as_ref()
        .expect("preview")
        .deadline()
        .is_some());
    wait_for_preview_refill(&mut app);
    let state = app.picker_preview.as_ref().expect("preview");
    assert_eq!(state.top_line(), before);
    assert!(state.first_line() > 0);
    assert_eq!(state.focus_line(), Some(50));
    assert_eq!(selected(&app), Some(0));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_preview_clamps_at_the_first_and_last_lines() {
    let root = temp_dir("picker_preview_clamp");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    for _ in 0..20 {
        scroll_at(&mut app, MouseEventKind::ScrollUp, preview);
    }
    assert_eq!(preview_top(&app), 0);
    for _ in 0..40 {
        scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    }
    let body_height = preview.height.saturating_sub(1);
    assert_eq!(preview_top(&app), TOTAL_LINES - body_height);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_preview_works_in_stacked_layout_and_after_resize() {
    let root = temp_dir("picker_preview_layout");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    app.set_screen_size(60, SCREEN_HEIGHT);
    wait_for_preview(&mut app);
    let stacked_viewport = viewport(60);
    let stacked_layout = app
        .active_picker_layout(&stacked_viewport)
        .expect("stacked layout");
    let stacked_preview = stacked_layout.preview.expect("stacked preview");
    assert!(stacked_preview.y > stacked_layout.results.y);
    app.sync_active_picker_view(&stacked_viewport);
    let before = preview_top(&app);
    scroll_at(&mut app, MouseEventKind::ScrollDown, stacked_preview);
    assert_eq!(preview_top(&app), before + WHEEL_LINES.unsigned_abs());

    app.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let wide_viewport = viewport(SCREEN_WIDTH);
    let wide_layout = app
        .active_picker_layout(&wide_viewport)
        .expect("wide layout");
    let wide_preview = wide_layout.preview.expect("wide preview");
    assert!(wide_preview.x > wide_layout.results.x);
    app.sync_active_picker_view(&wide_viewport);
    let before = preview_top(&app);
    scroll_at(&mut app, MouseEventKind::ScrollDown, wide_preview);
    assert_eq!(preview_top(&app), before + WHEEL_LINES.unsigned_abs());
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn preview_clicks_are_noops() {
    let root = temp_dir("picker_preview_click");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    let before = preview_top(&app);
    let before_cursor = cursor(&app);
    click_at(&mut app, preview);
    assert_eq!(preview_top(&app), before);
    assert_eq!(selected(&app), Some(0));
    assert_eq!(cursor(&app), before_cursor);
    assert!(app.picker.is_some());
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn horizontal_wheel_over_preview_scrolls_without_changing_results() {
    let root = temp_dir("picker_preview_horizontal_wheel");
    write_wide_lines(&root, "wide.txt", TOTAL_LINES, 200);
    let mut first = row("wide.txt", 51);
    first.display = "y".repeat(200);
    let mut app = preview_app(&root, vec![first, row("wide.txt", 1)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    let before_top = preview_top(&app);
    let before_cursor = cursor(&app);
    let key = app.picker_preview_key.clone();
    scroll_at(&mut app, MouseEventKind::ScrollRight, preview);
    assert_eq!(preview_left(&app), WHEEL_COLUMNS as usize);
    assert_eq!(preview_top(&app), before_top);
    assert_eq!(selected(&app), Some(0));
    assert_eq!(result_view_top(&app), 0);
    assert_eq!(result_view_left(&app), 0);
    assert_eq!(cursor(&app), before_cursor);
    assert_eq!(app.picker_preview_key, key);
    assert!(app
        .picker_preview
        .as_ref()
        .expect("preview")
        .deadline()
        .is_none());
    scroll_at(&mut app, MouseEventKind::ScrollLeft, preview);
    assert_eq!(preview_left(&app), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn horizontal_page_over_preview_uses_the_text_width() {
    let root = temp_dir("picker_preview_horizontal_page");
    write_wide_lines(&root, "wide.txt", TOTAL_LINES, 200);
    let mut app = preview_app(&root, vec![row("wide.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    let mut event = mouse_event(MouseEventKind::ScrollRight, preview);
    event.modifiers = KeyModifiers::SHIFT;
    app.handle_mouse(event).expect("page");
    let text_width = preview
        .width
        .saturating_sub(line_number_gutter_width(TOTAL_LINES));
    assert_eq!(preview_left(&app), text_width);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn horizontal_wheel_over_preview_clamps_to_the_widest_loaded_line() {
    let root = temp_dir("picker_preview_horizontal_clamp");
    write_wide_lines(&root, "wide.txt", TOTAL_LINES, 200);
    let mut app = preview_app(&root, vec![row("wide.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    for _ in 0..50 {
        scroll_at(&mut app, MouseEventKind::ScrollRight, preview);
    }
    let text_width = preview
        .width
        .saturating_sub(line_number_gutter_width(TOTAL_LINES));
    assert_eq!(preview_left(&app), 200 - text_width);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn selecting_a_new_result_resets_preview_left() {
    let root = temp_dir("picker_preview_horizontal_reset");
    write_wide_lines(&root, "wide.txt", TOTAL_LINES, 200);
    let mut app = preview_app(&root, vec![row("wide.txt", 51), row("wide.txt", 1)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    scroll_at(&mut app, MouseEventKind::ScrollRight, preview);
    assert_eq!(preview_left(&app), WHEEL_COLUMNS as usize);
    app.picker
        .as_mut()
        .expect("picker")
        .handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    wait_for_preview(&mut app);
    assert_eq!(selected(&app), Some(1));
    assert_eq!(preview_left(&app), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn resizing_the_preview_clamps_horizontal_scroll() {
    let root = temp_dir("picker_preview_horizontal_resize");
    write_wide_lines(&root, "wide.txt", TOTAL_LINES, 200);
    let mut app = preview_app(&root, vec![row("wide.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    for _ in 0..50 {
        scroll_at(&mut app, MouseEventKind::ScrollRight, preview);
    }
    let before = preview_left(&app);
    app.set_screen_size(120, SCREEN_HEIGHT);
    let wide_viewport = viewport(120);
    app.sync_active_picker_view(&wide_viewport);
    let wide_preview = app
        .active_picker_layout(&wide_viewport)
        .expect("layout")
        .preview
        .expect("preview");
    let text_width = wide_preview
        .width
        .saturating_sub(line_number_gutter_width(TOTAL_LINES));
    let expected = 200 - text_width;
    assert!(expected < before);
    assert_eq!(preview_left(&app), expected);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_results_still_scrolls_results_and_refreshes_the_preview() {
    let root = temp_dir("picker_preview_results_wheel");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let rows = (0..50)
        .map(|index| row("long.txt", index * 2 + 1))
        .collect();
    let mut app = preview_app(&root, rows);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let results = app
        .active_picker_layout(&viewport(SCREEN_WIDTH))
        .expect("layout")
        .results;
    assert_eq!(preview_top(&app), 0);
    scroll_at(&mut app, MouseEventKind::ScrollDown, results);
    assert_eq!(selected(&app), Some(3));
    assert_eq!(result_view_top(&app), 3);
    wait_for_preview(&mut app);
    assert_eq!(preview_top(&app), 1);
    assert_eq!(selected(&app), Some(3));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn selecting_a_new_result_after_scrolling_resets_the_preview_to_its_focus_line() {
    let root = temp_dir("picker_preview_reset");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51), row("long.txt", 21)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    assert_eq!(preview_top(&app), 48);
    app.picker
        .as_mut()
        .expect("picker")
        .handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    wait_for_preview(&mut app);
    assert_eq!(selected(&app), Some(1));
    assert_eq!(preview_top(&app), 15);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_a_loading_preview_is_a_noop() {
    let root = temp_dir("picker_preview_loading");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    app.picker_preview_tick();
    let preview = preview_rect(&app);
    let key = app.picker_preview_key.clone();
    let deadline = app
        .picker_preview
        .as_ref()
        .expect("preview state")
        .deadline();
    assert!(deadline.is_some());
    scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    assert_eq!(preview_top(&app), 0);
    assert_eq!(app.picker_preview_key, key);
    assert_eq!(
        app.picker_preview
            .as_ref()
            .expect("preview state")
            .deadline(),
        deadline
    );
    assert_eq!(selected(&app), Some(0));
    assert_eq!(result_view_top(&app), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn wheel_over_an_absent_preview_is_a_noop() {
    let root = temp_dir("picker_preview_absent");
    write_lines(&root, "long.txt", TOTAL_LINES);
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    let preview = preview_rect(&app);
    scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    assert!(app.picker_preview.is_none());
    assert_eq!(selected(&app), Some(0));
    assert_eq!(result_view_top(&app), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn scrolling_at_the_end_of_a_newline_terminated_preview_does_not_schedule_a_refill() {
    let root = temp_dir("picker_preview_eof_newline");
    let path = root.join("long.txt");
    let text = (0..TOTAL_LINES)
        .map(|index| format!("line {index}\n"))
        .collect::<String>();
    std::fs::write(&path, text).expect("write preview file");
    let mut app = preview_app(&root, vec![row("long.txt", 51)]);
    wait_for_preview(&mut app);
    sync_preview_height(&mut app);
    let preview = preview_rect(&app);
    for _ in 0..100 {
        scroll_at(&mut app, MouseEventKind::ScrollDown, preview);
    }
    let state = app.picker_preview.as_ref().expect("preview");
    assert!(state.deadline().is_none());
    std::fs::remove_dir_all(root).expect("cleanup");
}
