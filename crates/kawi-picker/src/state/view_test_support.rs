use super::tests::key;
use super::*;
use crossterm::event::KeyCode;

pub(super) fn row(index: usize) -> PickerRow {
    PickerRow {
        display: format!("file-{index:02}.rs"),
        path: format!("file-{index:02}.rs"),
        line: None,
        column: None,
        buffer: None,
        secondary: None,
        deprecated: false,
        id: Some(index as u64),
    }
}

pub(super) fn rows(count: usize) -> Vec<PickerRow> {
    (0..count).map(row).collect()
}

pub(super) fn picker(count: usize) -> Picker {
    Picker::locations("Rows", rows(count))
}

pub(super) fn long_picker() -> Picker {
    let mut picker = picker(20);
    picker.set_view_height(5);
    picker
}

pub(super) fn scrolled_picker(offset: isize) -> Picker {
    let mut picker = long_picker();
    picker.scroll_view(offset);
    picker
}

pub(super) fn horizontally_scrolled_picker() -> Picker {
    let mut picker = long_picker();
    picker.set_view_width(10, 30);
    picker.scroll_view_horizontal(12, false);
    picker
}

pub(super) fn bottom_picker() -> Picker {
    let mut picker = long_picker();
    press(&mut picker, KeyCode::End);
    picker
}

pub(super) fn grep_picker() -> Picker {
    let mut picker = Picker::grep();
    picker.set_hits(
        (0..20)
            .map(|index| GrepHit {
                path: format!("file-{index:02}.rs"),
                line: 1,
                column: 1,
                text: "needle".to_string(),
            })
            .collect(),
    );
    picker.set_view_height(5);
    picker
}

pub(super) fn press(picker: &mut Picker, code: KeyCode) {
    picker.handle_key(key(code));
}

pub(super) fn press_n(picker: &mut Picker, code: KeyCode, times: usize) {
    for _ in 0..times {
        press(picker, code);
    }
}
