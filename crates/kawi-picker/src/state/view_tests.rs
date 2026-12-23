use super::view_test_support::*;
use super::*;
use crossterm::event::KeyCode;

#[test]
fn scrolling_down_moves_the_view_by_the_delta() {
    let mut picker = long_picker();
    press_n(&mut picker, KeyCode::Down, 4);
    picker.scroll_view(3);
    assert_eq!(picker.view_top(), 3);
}

#[test]
fn scrolling_down_clamps_a_selection_above_the_new_top() {
    let mut picker = long_picker();
    picker.scroll_view(3);
    assert_eq!(picker.selected(), Some(3));
}

#[test]
fn scrolling_up_moves_the_view_toward_the_top() {
    let mut picker = scrolled_picker(3);
    picker.scroll_view(-2);
    assert_eq!(picker.view_top(), 1);
}

#[test]
fn scrolling_up_keeps_a_visible_selection_in_place() {
    let mut picker = scrolled_picker(3);
    picker.scroll_view(-2);
    assert_eq!(picker.selected(), Some(3));
}

#[test]
fn scrolling_from_the_top_keeps_the_view_at_zero() {
    let mut picker = long_picker();
    picker.scroll_view(-3);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn scrolling_past_the_last_page_clamps_the_view() {
    let mut picker = long_picker();
    picker.scroll_view(100);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn scrolling_past_the_last_page_clamps_the_selection() {
    let mut picker = long_picker();
    picker.scroll_view(100);
    assert_eq!(picker.selected(), Some(15));
}

#[test]
fn scrolling_up_by_the_minimum_delta_clamps_to_the_top() {
    let mut picker = scrolled_picker(3);
    picker.scroll_view(isize::MIN);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn scrolling_down_by_the_maximum_delta_clamps_to_the_last_page() {
    let mut picker = long_picker();
    picker.scroll_view(isize::MAX);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn scrolling_without_a_height_keeps_the_selection_unchanged() {
    let mut picker = picker(20);
    press_n(&mut picker, KeyCode::Down, 10);
    picker.scroll_view(3);
    assert_eq!(picker.selected(), Some(10));
}

#[test]
fn scrolling_an_empty_list_keeps_the_top_at_zero() {
    let mut picker = Picker::files();
    picker.set_view_height(5);
    picker.scroll_view(3);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn scrolling_a_list_shorter_than_the_view_keeps_the_top_at_zero() {
    let mut picker = picker(3);
    picker.set_view_height(5);
    picker.scroll_view(3);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn setting_the_view_height_reveals_the_selection() {
    let mut picker = picker(20);
    press(&mut picker, KeyCode::End);
    picker.set_view_height(5);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn shrinking_the_view_reveals_the_selection() {
    let mut picker = bottom_picker();
    picker.set_view_height(3);
    assert_eq!(picker.view_top(), 17);
}

#[test]
fn setting_the_view_height_to_zero_resets_the_top() {
    let mut picker = bottom_picker();
    picker.set_view_height(0);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn restoring_the_view_height_reveals_the_selection_again() {
    let mut picker = bottom_picker();
    picker.set_view_height(0);
    picker.set_view_height(5);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn horizontal_scrolling_moves_the_view_by_the_delta() {
    let mut picker = long_picker();
    picker.set_view_width(10, 30);
    picker.scroll_view_horizontal(6, false);
    assert_eq!(picker.view_left(), 6);
    picker.scroll_view_horizontal(-2, false);
    assert_eq!(picker.view_left(), 4);
}

#[test]
fn horizontal_scrolling_clamps_at_zero_and_max_left() {
    let mut picker = long_picker();
    picker.set_view_width(10, 30);
    picker.scroll_view_horizontal(100, false);
    assert_eq!(picker.view_left(), 30);
    picker.scroll_view_horizontal(-100, false);
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn horizontal_page_steps_use_the_view_width() {
    let mut picker = long_picker();
    picker.set_view_width(10, 30);
    picker.scroll_view_horizontal(6, true);
    assert_eq!(picker.view_left(), 10);
    picker.scroll_view_horizontal(6, true);
    assert_eq!(picker.view_left(), 20);
}

#[test]
fn content_narrower_than_the_view_keeps_left_at_zero() {
    let mut picker = long_picker();
    picker.set_view_width(40, 0);
    picker.scroll_view_horizontal(6, false);
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn resizing_the_view_clamps_left() {
    let mut picker = horizontally_scrolled_picker();
    picker.set_view_width(20, 10);
    assert_eq!(picker.view_left(), 10);
}

#[test]
fn setting_the_view_width_to_zero_resets_left() {
    let mut picker = horizontally_scrolled_picker();
    picker.set_view_width(0, 30);
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn setting_the_view_height_to_zero_resets_left() {
    let mut picker = horizontally_scrolled_picker();
    picker.set_view_height(0);
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn a_new_query_resets_left() {
    let mut picker = horizontally_scrolled_picker();
    picker.set_query("file");
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn clearing_hits_resets_left() {
    let mut picker = horizontally_scrolled_picker();
    picker.clear_hits();
    assert_eq!(picker.view_left(), 0);
}

#[test]
fn selection_and_vertical_scrolling_preserve_left() {
    let mut picker = horizontally_scrolled_picker();
    press(&mut picker, KeyCode::Down);
    picker.scroll_view(2);
    assert_eq!(picker.view_left(), 12);
}

#[test]
fn horizontal_scrolling_preserves_selection_and_top() {
    let mut picker = horizontally_scrolled_picker();
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Down);
    let selected = picker.selected();
    let top = picker.view_top();
    picker.scroll_view_horizontal(6, false);
    assert_eq!(picker.selected(), selected);
    assert_eq!(picker.view_top(), top);
}

#[test]
fn workspace_symbol_updates_preserve_left_until_sync_clamps_it() {
    let mut picker = Picker::workspace_symbols("Symbols");
    picker.set_view_height(5);
    picker.set_view_width(10, 30);
    picker.set_workspace_symbols(vec![wide_row("abcdefghijklmnopqrstuvwxyz")]);
    picker.scroll_view_horizontal(6, false);
    picker.set_workspace_symbols(vec![wide_row("abcdefghij")]);
    assert_eq!(picker.view_left(), 6);
    picker.set_view_width(10, 2);
    assert_eq!(picker.view_left(), 2);
}

fn wide_row(display: &str) -> PickerRow {
    PickerRow {
        display: display.to_string(),
        path: "main.rs".to_string(),
        line: None,
        column: None,
        buffer: None,
        secondary: None,
        deprecated: false,
        id: None,
    }
}

#[test]
fn a_zero_height_view_keeps_horizontal_scrolling_disabled() {
    let mut picker = long_picker();
    picker.set_view_height(0);
    picker.set_view_width(10, 30);
    picker.scroll_view_horizontal(6, false);
    assert_eq!(picker.view_left(), 0);
}
