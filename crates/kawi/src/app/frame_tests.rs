use std::fs;
use std::path::PathBuf;

use super::frame::picker_row_icon;
use super::App;
use crate::keymap::Flavor;
use crate::test_support::temp_dir;
use kawi_buffer::Buffer;
use kawi_picker::{PickerKind, PickerRow};
use kawi_tui::frame::{DiagnosticSeverity, Sign};
use kawi_tui::icons;

fn split_app(name: &str) -> (PathBuf, App) {
    let dir = temp_dir(name);
    let alpha = dir.join("alpha.txt").to_string_lossy().into_owned();
    let bravo = dir.join("bravo.txt").to_string_lossy().into_owned();
    fs::write(&alpha, "alpha\n").unwrap();
    fs::write(&bravo, "bravo\n").unwrap();
    let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
    app.editor.edit_file(Some(&alpha), false).unwrap();
    app.split_window(true, Some(bravo)).unwrap();
    (dir, app)
}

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
fn inactive_panes_reserve_the_sign_column() {
    let (dir, mut app) = split_app("frame_sign_column");
    app.update_signcolumn_width();
    let layout = app.window_layout();
    let panes = app.frame_panes(&layout);
    let inactive = panes
        .iter()
        .find(|pane| !pane.active)
        .expect("inactive pane");
    let signs = inactive.signs.as_ref().expect("reserved sign column");
    assert!(signs.iter().all(Option::is_none));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn hidden_sign_columns_stay_hidden_in_inactive_panes() {
    let (dir, mut app) = split_app("frame_sign_column_hidden");
    app.execute_command_text("set signcolumn=never").unwrap();
    let layout = app.window_layout();
    let panes = app.frame_panes(&layout);
    let inactive = panes
        .iter()
        .find(|pane| !pane.active)
        .expect("inactive pane");
    assert!(inactive.signs.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inactive_panes_show_diagnostic_signs() {
    let (dir, mut app) = split_app("frame_inactive_signs");
    let alpha = dir.join("alpha.txt");
    app.problems.replace_lsp_test(
        "fake",
        &alpha,
        vec![crate::test_support::diagnostic(
            0,
            kawi_lsp::DiagnosticSeverity::Error,
            "broken",
        )],
    );
    app.update_signcolumn_width();
    let layout = app.window_layout();
    let panes = app.frame_panes(&layout);
    let inactive = panes
        .iter()
        .find(|pane| !pane.active)
        .expect("inactive pane");
    assert_eq!(
        inactive.signs.as_ref().expect("signs")[0],
        Some(Sign::Diagnostic(DiagnosticSeverity::Error))
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inactive_panes_underline_diagnostics() {
    let (dir, mut app) = split_app("frame_inactive_spans");
    let alpha = dir.join("alpha.txt");
    app.problems.replace_lsp_test(
        "fake",
        &alpha,
        vec![crate::test_support::diagnostic(
            0,
            kawi_lsp::DiagnosticSeverity::Warning,
            "hmm",
        )],
    );
    let layout = app.window_layout();
    let panes = app.frame_panes(&layout);
    let inactive = panes
        .iter()
        .find(|pane| !pane.active)
        .expect("inactive pane");
    assert_eq!(inactive.diagnostic_spans.len(), 1);
    fs::remove_dir_all(dir).unwrap();
}
