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
