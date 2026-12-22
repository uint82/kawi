use super::tests::key;
use super::view_test_support::*;
use super::*;
use crossterm::event::KeyCode;

#[test]
fn moving_down_past_the_view_scrolls_one_row() {
    let mut picker = long_picker();
    press_n(&mut picker, KeyCode::Down, 5);
    assert_eq!(picker.view_top(), 1);
}

#[test]
fn moving_up_past_the_view_scrolls_one_row() {
    let mut picker = bottom_picker();
    press_n(&mut picker, KeyCode::Up, 5);
    assert_eq!(picker.view_top(), 14);
}

#[test]
fn wrapping_up_reveals_the_last_row() {
    let mut picker = long_picker();
    press(&mut picker, KeyCode::Up);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn wrapping_down_reveals_the_first_row() {
    let mut picker = bottom_picker();
    press(&mut picker, KeyCode::Down);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn paging_scrolls_to_the_new_selection() {
    let mut picker = long_picker();
    press(&mut picker, KeyCode::PageDown);
    assert_eq!(picker.view_top(), 6);
}

#[test]
fn end_reveals_the_last_page() {
    let mut picker = long_picker();
    press(&mut picker, KeyCode::End);
    assert_eq!(picker.view_top(), 15);
}

#[test]
fn home_reveals_the_first_page() {
    let mut picker = bottom_picker();
    press(&mut picker, KeyCode::Home);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn selecting_a_symbol_reveals_it_in_the_view() {
    let mut picker = picker(20);
    picker.set_view_height(5);
    assert!(picker.select_symbol(12));
    assert_eq!(picker.view_top(), 8);
}

#[test]
fn filtering_rows_resets_the_top_to_zero() {
    let mut picker = bottom_picker();
    picker.set_query("file");
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn starting_a_new_grep_query_resets_the_top_to_zero() {
    let mut picker = grep_picker();
    press(&mut picker, KeyCode::End);
    picker.handle_key(key(KeyCode::Char('x')));
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn clearing_grep_hits_resets_the_top_to_zero() {
    let mut picker = grep_picker();
    press(&mut picker, KeyCode::End);
    picker.clear_hits();
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn replacing_rows_keeps_the_top_when_the_selection_stays_in_view() {
    let mut picker = picker(20);
    picker.set_view_height(5);
    press_n(&mut picker, KeyCode::Down, 10);
    picker.set_locations(rows(20));
    assert_eq!(picker.view_top(), 6);
}

#[test]
fn appending_rows_keeps_the_current_top() {
    let mut picker = picker(10);
    picker.set_view_height(3);
    press_n(&mut picker, KeyCode::Down, 9);
    picker.set_locations(rows(20));
    assert_eq!(picker.view_top(), 7);
}

#[test]
fn replacing_rows_reveals_a_preserved_selection_that_moves_up() {
    let mut picker = picker(20);
    picker.set_view_height(5);
    press_n(&mut picker, KeyCode::Down, 10);
    let mut updated = vec![row(10)];
    updated.extend(rows(10));
    picker.set_locations(updated);
    assert_eq!(picker.view_top(), 0);
}

#[test]
fn replacing_rows_with_a_shorter_list_clamps_the_view() {
    let mut picker = bottom_picker();
    picker.set_locations(rows(6));
    assert_eq!(picker.view_top(), 1);
}

#[test]
fn replacing_rows_with_a_shorter_list_clamps_the_selection() {
    let mut picker = bottom_picker();
    picker.set_locations(rows(6));
    assert_eq!(picker.selected(), Some(5));
}

#[test]
fn replacing_rows_with_an_empty_list_resets_the_view() {
    let mut picker = bottom_picker();
    picker.set_locations(Vec::new());
    assert_eq!((picker.view_top(), picker.selected()), (0, None));
}

#[test]
fn clicking_a_visible_row_selects_its_absolute_index() {
    let mut picker = scrolled_picker(3);
    assert!(picker.click_row(4));
    assert_eq!(picker.selected(), Some(7));
}

#[test]
fn clicking_a_visible_row_keeps_the_top() {
    let mut picker = scrolled_picker(3);
    picker.click_row(4);
    assert_eq!(picker.view_top(), 3);
}

#[test]
fn clicking_the_selected_row_reports_no_change() {
    let mut picker = long_picker();
    assert!(!picker.click_row(0));
}

#[test]
fn clicking_past_the_last_row_is_ignored() {
    let mut picker = picker(3);
    picker.set_view_height(5);
    assert!(!picker.click_row(3));
}

#[test]
fn clicking_past_the_visible_rows_is_ignored() {
    let mut picker = long_picker();
    assert!(!picker.click_row(5));
}

#[test]
fn clicking_without_a_height_selects_the_row() {
    let mut picker = picker(20);
    assert!(picker.click_row(2));
    assert_eq!(picker.selected(), Some(2));
}

#[test]
fn clicking_an_empty_list_is_ignored() {
    let mut picker = Picker::files();
    picker.set_view_height(5);
    assert!(!picker.click_row(0));
}
