use super::frame::{picker_row_icon, status_icon};
use kawi_picker::{PickerKind, PickerRow};
use kawi_tui::icons;

fn row(path: &str) -> PickerRow {
    PickerRow {
        display: path.to_string(),
        path: path.to_string(),
        line: None,
        column: None,
        buffer: None,
        secondary: None,
        deprecated: false,
        id: None,
    }
}

#[test]
fn branch_picker_uses_the_branch_icon() {
    let icon = picker_row_icon(PickerKind::GitBranches, &row(""), true);
    assert_eq!(icon, Some(icons::BRANCH));
}

#[test]
fn log_picker_uses_the_commit_icon() {
    let icon = picker_row_icon(PickerKind::GitLog, &row(""), true);
    assert_eq!(icon, Some(icons::COMMIT));
}

#[test]
fn path_rows_use_the_file_icon() {
    let icon = picker_row_icon(PickerKind::Files, &row("src/main.rs"), true);
    assert_eq!(icon, Some(icons::for_file("main.rs")));
}

#[test]
fn disabled_icons_return_none() {
    assert_eq!(
        picker_row_icon(PickerKind::GitBranches, &row(""), false),
        None
    );
}

#[test]
fn empty_paths_do_not_get_a_generic_icon() {
    assert_eq!(picker_row_icon(PickerKind::Locations, &row(""), true), None);
}

#[test]
fn directory_buffers_have_no_status_icon() {
    assert_eq!(status_icon(true, true, "test.c"), None);
}

#[test]
fn file_buffers_use_the_file_icon() {
    assert_eq!(
        status_icon(true, false, "src/main.rs"),
        Some(icons::for_file("main.rs"))
    );
}

#[test]
fn disabled_icons_hide_the_status_icon() {
    assert_eq!(status_icon(false, false, "src/main.rs"), None);
}
