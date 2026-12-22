use super::*;
use crate::app::lsp::DiagnosticUpdate;
use crate::test_support::{diagnostic, diagnostic_event};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_buffer::Buffer;
use kawi_lsp::DiagnosticSeverity;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn app_with_error(path: &Path) -> App {
    app_with_severity(path, DiagnosticSeverity::Error)
}

fn app_with_severity(path: &Path, severity: DiagnosticSeverity) -> App {
    let mut app = App::new(Buffer::from_string("value\n"), crate::keymap::Flavor::Vim);
    let diagnostics = vec![diagnostic(0, severity, "message")];
    app.problems
        .replace_lsp_test("fake", path, diagnostics.clone());
    app.lsp
        .apply_diagnostics_for_test(diagnostic_event("fake", path, diagnostics));
    app
}

fn request(path: &Path) -> VirtualTextRequest<'_> {
    VirtualTextRequest {
        path: Some(path),
        rows: &[0],
        cursor_row: 0,
        cursor_column: 0,
    }
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
        .expect("key");
}

fn has_underlines(app: &App, lines: &[String], rows: &[usize]) -> bool {
    !app.visible_diagnostic_spans(lines, rows).is_empty()
}

fn has_virtual_text(app: &App, path: &Path) -> bool {
    app.virtual_texts(request(path))[0].is_some()
}

#[test]
fn opened_line_moves_virtual_text_and_line_severity_immediately() {
    let dir = crate::test_support::temp_dir("diagnostic_rebase_virtual");
    let path = dir.join("main.rs");
    fs::write(&path, "one\ntwo\n").unwrap();
    let mut app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        crate::keymap::Flavor::Vim,
    );
    app.problems.replace_lsp_test(
        "fake",
        &path,
        vec![diagnostic(0, DiagnosticSeverity::Error, "message")],
    );
    app.sync_lsp();
    press(&mut app, KeyCode::Char('O'));
    for ch in "zero".chars() {
        press(&mut app, KeyCode::Char(ch));
    }
    press(&mut app, KeyCode::Esc);
    app.sync_lsp();
    let rows = [1];
    let request = VirtualTextRequest {
        path: Some(&path),
        rows: &rows,
        cursor_row: 1,
        cursor_column: 0,
    };
    assert!(app.virtual_texts(request)[0].is_some());
    let severities = app.line_diagnostic_severities(Some(&path), &[0, 1]);
    assert_eq!(
        severities,
        vec![None, Some(kawi_tui::frame::DiagnosticSeverity::Error)]
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn insert_mode_hides_existing_diagnostic_decorations() {
    let path = PathBuf::from("/tmp/visibility_existing.rs");
    let mut app = app_with_error(&path);
    let lines = vec!["value".to_string()];
    let rows = [0];
    assert!(has_underlines(&app, &lines, &rows));
    assert!(has_virtual_text(&app, &path));
    press(&mut app, KeyCode::Char('i'));
    assert!(!has_underlines(&app, &lines, &rows));
    assert!(!has_virtual_text(&app, &path));
}

#[test]
fn normal_mode_restores_diagnostic_decorations() {
    let path = PathBuf::from("/tmp/visibility_restore.rs");
    let mut app = app_with_error(&path);
    let lines = vec!["value".to_string()];
    let rows = [0];
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Esc);
    assert!(has_underlines(&app, &lines, &rows));
    assert!(has_virtual_text(&app, &path));
}

#[test]
fn replace_mode_hides_diagnostic_decorations() {
    let path = PathBuf::from("/tmp/visibility_replace.rs");
    let mut app = app_with_error(&path);
    let lines = vec!["value".to_string()];
    let rows = [0];
    press(&mut app, KeyCode::Char('R'));
    assert!(!has_underlines(&app, &lines, &rows));
    assert!(!has_virtual_text(&app, &path));
}

#[test]
fn queued_diagnostic_updates_show_when_insert_mode_ends() {
    let path = PathBuf::from("/tmp/visibility_queued.rs");
    let mut app = App::new(Buffer::from_string("value\n"), crate::keymap::Flavor::Vim);
    press(&mut app, KeyCode::Char('i'));
    let diagnostics = vec![diagnostic(0, DiagnosticSeverity::Error, "message")];
    app.lsp
        .apply_diagnostics_for_test(diagnostic_event("fake", &path, diagnostics.clone()));
    app.lsp
        .queue_diagnostic_update(DiagnosticUpdate::Replace(diagnostic_event(
            "fake",
            &path,
            diagnostics,
        )));
    let lines = vec!["value".to_string()];
    let rows = [0];
    assert!(!has_underlines(&app, &lines, &rows));
    assert!(!has_virtual_text(&app, &path));
    press(&mut app, KeyCode::Esc);
    assert!(app.apply_diagnostic_updates());
    assert!(has_underlines(&app, &lines, &rows));
    assert!(has_virtual_text(&app, &path));
}

#[test]
fn warning_filter_hides_hint_underlines_on_both_span_paths() {
    let path = PathBuf::from("/tmp/visibility_filter_hint.rs");
    let mut app = app_with_severity(&path, DiagnosticSeverity::Hint);
    app.diagnostic_options.virtual_severity = SeverityFilter::Warning;
    let lines = vec!["value".to_string()];
    let rows = [0];
    assert!(!has_underlines(&app, &lines, &rows));
    assert!(app
        .diagnostic_spans_for_path(Some(&path), &lines, &rows)
        .is_empty());
}

#[test]
fn warning_filter_still_shows_a_warning_underline() {
    let path = PathBuf::from("/tmp/visibility_filter_warning.rs");
    let mut app = app_with_severity(&path, DiagnosticSeverity::Warning);
    app.diagnostic_options.virtual_severity = SeverityFilter::Warning;
    let lines = vec!["value".to_string()];
    let rows = [0];
    assert!(has_underlines(&app, &lines, &rows));
}

#[test]
fn warning_filter_hides_hint_virtual_text() {
    let path = PathBuf::from("/tmp/visibility_filter_virtual.rs");
    let mut app = app_with_severity(&path, DiagnosticSeverity::Hint);
    app.diagnostic_options.virtual_severity = SeverityFilter::Warning;
    assert!(!has_virtual_text(&app, &path));
}

#[test]
fn editing_clears_active_underlines_before_the_change_debounce() {
    let dir = crate::test_support::temp_dir("diagnostic_underline_immediate");
    let path = dir.join("main.rs");
    fs::write(&path, "value\n").unwrap();
    let mut app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        crate::keymap::Flavor::Vim,
    );
    app.sync_lsp();
    let diagnostics = vec![diagnostic(0, DiagnosticSeverity::Error, "message")];
    app.problems
        .replace_lsp_test("fake", &path, diagnostics.clone());
    app.lsp
        .apply_diagnostics_for_test(diagnostic_event("fake", &path, diagnostics));
    let lines = vec!["value".to_string()];
    let rows = [0];
    assert!(has_underlines(&app, &lines, &rows));
    press(&mut app, KeyCode::Char('x'));
    app.sync_lsp();
    assert!(app.lsp.change_wait_timeout(Instant::now()).is_some());
    let edited = vec!["alue".to_string()];
    assert!(!has_underlines(&app, &edited, &rows));
    let _ = fs::remove_dir_all(dir);
}
