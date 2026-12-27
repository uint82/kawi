use std::fs;

use crossterm::event::{KeyCode, KeyModifiers};
use kawi_plugin::Capability;

use super::interactions::{
    open_finder, send_key, temp_root, type_text, wait_closed, wait_filtered,
};
use super::{loaded, press, wait_until, PLUGIN};

const LISTING_FAILED_MESSAGE: &str = "Find Files: file listing failed";
const OVERLAY_FAILED_MESSAGE: &str = "Find Files: could not open the finder overlay";
const BUFFER_DENIED: &str = "open failed: capability denied: editor.buffers.write";
const WINDOWS_DENIED: &str = "window lookup failed: capability denied: editor.windows";

#[test]
fn denied_process_spawn_closes_the_session_without_an_overlay() {
    let root = temp_root("deny-spawn");
    let mut app = loaded(&root);
    revoke(&mut app, Capability::ProcessSpawn);
    start_finder(&mut app);

    wait_for_failure(&mut app);
    assert_eq!(app.last_message(), Some(LISTING_FAILED_MESSAGE));
    assert!(app.plugin_overlays.view().is_none());
    assert_editor_unchanged(&app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_overlay_open_closes_the_session_and_stops_the_job() {
    let root = temp_root("deny-overlay");
    let mut app = loaded(&root);
    revoke(&mut app, Capability::UiOverlay);
    start_finder(&mut app);

    wait_for_failure(&mut app);
    assert_eq!(app.last_message(), Some(OVERLAY_FAILED_MESSAGE));
    assert!(app.plugin_overlays.view().is_none());
    assert_editor_unchanged(&app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_buffer_write_keeps_the_overlay_and_rows() {
    let root = temp_root("deny-buffer");
    let mut app = loaded(&root);
    open_finder(&mut app);
    type_text(&mut app, "beta.txt");
    wait_filtered(&mut app, "beta.txt", 1);
    revoke(&mut app, Capability::EditorBuffersWrite);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_notice(&mut app, BUFFER_DENIED);
    let view = app.plugin_overlays.view().expect("overlay remains");
    assert_eq!(view.lines.len(), 1);
    assert_eq!(view.lines[0].spans[0].text, "beta.txt");
    assert_eq!(view.selected, Some(0));
    assert_editor_unchanged(&app);
    assert_eq!(app.last_message(), None);

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);
    assert_editor_unchanged(&app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_window_lookup_keeps_the_opened_buffer_and_overlay() {
    let root = temp_root("deny-window");
    let mut app = loaded(&root);
    open_finder(&mut app);
    type_text(&mut app, "beta.txt");
    wait_filtered(&mut app, "beta.txt", 1);
    let windows = app.windows.len();
    revoke(&mut app, Capability::EditorWindows);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_notice(&mut app, WINDOWS_DENIED);
    let view = app.plugin_overlays.view().expect("overlay remains");
    assert_eq!(view.lines.len(), 1);
    assert_eq!(view.lines[0].spans[0].text, "beta.txt");
    assert!(app.editor.filename().ends_with("beta.txt"));
    assert_eq!(app.editor.text_lines(), vec!["second"]);
    assert_eq!(app.windows.len(), windows);
    assert_eq!(app.last_message(), None);

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);
    assert!(app.editor.filename().ends_with("beta.txt"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn denied_filesystem_read_never_lists_workspace_files() {
    let root = temp_root("deny-fs-read");
    let mut app = loaded(&root);
    revoke(&mut app, Capability::FsRead);
    if !kawi_process::sandbox_status().is_enforced() {
        fs::remove_dir_all(root).unwrap();
        return;
    }
    start_finder(&mut app);

    wait_until(&mut app, |app| {
        let finished = app.plugin_overlays.view().is_some_and(|view| {
            view.title == "Find Files: " && view.status == "0 matches | 0/0 | complete"
        });
        finished || (app.plugin_overlays.view().is_none() && app.last_message().is_some())
    });
    if app.plugin_overlays.view().is_some() {
        let view = app.plugin_overlays.view().expect("open overlay");
        assert!(view.lines.is_empty());
        send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        wait_closed(&mut app);
    } else {
        assert!(app.last_message().is_some());
    }
    assert_editor_unchanged(&app);
    assert_eq!(super::interactions::active_jobs(&app), 0);
    fs::remove_dir_all(root).unwrap();
}

fn revoke(app: &mut crate::app::App, capability: Capability) {
    let mut grants = app.plugins.capabilities.snapshot();
    let removed = grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&capability);
    assert!(removed.is_some(), "{capability:?}");
    app.plugins.capabilities.replace(grants);
}

fn start_finder(app: &mut crate::app::App) {
    press(app, ' ');
    press(app, 'p');
    press(app, 'f');
}

fn wait_for_failure(app: &mut crate::app::App) {
    wait_until(app, |app| {
        !app.plugins.in_flight.contains(PLUGIN) && app.last_message().is_some()
    });
    assert_eq!(super::interactions::active_jobs(app), 0);
}

fn wait_notice(app: &mut crate::app::App, notice: &str) {
    wait_until(app, |app| {
        app.plugin_overlays
            .view()
            .is_some_and(|view| view.status.contains(notice))
    });
}

fn assert_editor_unchanged(app: &crate::app::App) {
    assert_eq!(app.editor.filename(), "[No Name]");
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert_eq!(app.editor.buffer_count(), 1);
}

#[cfg(unix)]
#[test]
fn workspace_scope_rejects_traversal_symlinks_and_foreign_paths() {
    let root = temp_root("scope");
    let outside = temp_root("scope-outside");
    let outside_file = outside.join("outside.txt");
    fs::write(&outside_file, "outside").unwrap();
    let link = root.join("link.txt");
    std::os::unix::fs::symlink(&outside_file, &link).unwrap();
    let app = loaded(&root);

    assert!(app
        .plugins
        .resolve_buffer_path(PLUGIN, "$WORKSPACE/beta.txt")
        .is_some());
    assert!(app
        .plugins
        .resolve_buffer_path(PLUGIN, "$WORKSPACE/../scope-outside/outside.txt")
        .is_none());
    assert!(app
        .plugins
        .resolve_buffer_path(PLUGIN, "$WORKSPACE/link.txt")
        .is_none());
    assert!(app
        .plugins
        .resolve_buffer_path(PLUGIN, outside_file.to_str().unwrap())
        .is_none());
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(outside).unwrap();
}
