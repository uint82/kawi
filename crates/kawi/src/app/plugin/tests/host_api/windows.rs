use std::fs;
use std::path::Path;

use kawi_plugin::{Capability, Scope, BUFFER_MODIFIED, LAST_WINDOW, WINDOW_NOT_FOUND};
use serde_json::{json, Value};

use super::{app, grant, grant_all, request, PLUGIN};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

#[test]
fn opens_focuses_and_closes_windows() {
    let mut app = app();
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);

    let value = request(&mut app, "window.list", Value::Null).expect("list windows");
    let infos: Vec<kawi_plugin::WindowInfo> = serde_json::from_value(value).expect("windows");
    assert_eq!(infos.len(), 1);
    assert!(infos[0].active);

    let value = request(
        &mut app,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    )
    .expect("open split");
    let opened: kawi_plugin::WindowInfo = serde_json::from_value(value).expect("window");
    assert!(opened.active);
    assert_eq!(app.windows.len(), 2);

    let _ = request(&mut app, "window.focus", json!({ "window": 1 })).expect("focus");
    assert_eq!(app.windows.active(), 1);

    let value = request(
        &mut app,
        "window.close",
        json!({ "window": opened.window, "force": false }),
    )
    .expect("close split");
    let remaining: kawi_plugin::WindowInfo = serde_json::from_value(value).expect("window");
    assert_eq!(remaining.window, 1);
    assert_eq!(app.windows.len(), 1);

    let error = request(
        &mut app,
        "window.close",
        json!({ "window": 1, "force": false }),
    )
    .expect_err("last window");
    assert_eq!(error.code, LAST_WINDOW);

    let error =
        request(&mut app, "window.get", json!({ "window": 99 })).expect_err("unknown window");
    assert_eq!(error.code, WINDOW_NOT_FOUND);
}

#[test]
fn closing_a_window_with_unsaved_changes_requires_force() {
    let mut app = app();
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);

    let value = request(
        &mut app,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    )
    .expect("open split");
    let opened: kawi_plugin::WindowInfo = serde_json::from_value(value).expect("window");
    app.editor.apply(kawi_editor::Action::EnterInsert);
    app.editor.apply(kawi_editor::Action::InsertChar('x'));
    app.editor.apply(kawi_editor::Action::ExitInsert);

    let error = request(
        &mut app,
        "window.close",
        json!({ "window": opened.window, "force": false }),
    )
    .expect_err("modified buffer");
    assert_eq!(error.code, BUFFER_MODIFIED);

    request(
        &mut app,
        "window.close",
        json!({ "window": opened.window, "force": true }),
    )
    .expect("forced close");
    assert_eq!(app.windows.len(), 1);
    assert_eq!(app.editor.buffer_is_dirty(1), Some(true));
}

fn gated_app(root: &Path) -> App {
    write_manifest(root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(root);
    app
}

fn split_app_without_grant(root: &Path) -> App {
    let mut app = gated_app(root);
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);
    request(
        &mut app,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    )
    .expect("open split");
    grant_all(&mut app, []);
    app
}

fn assert_denied_windows(app: &mut App, method: &str, params: Value) {
    let before = app.plugins.logs(PLUGIN);
    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, method, params);
    assert!(!redraw);

    let capability = Capability::EditorWindows.name();
    let mut expected = before;
    expected.extend([
        format!("denied {capability}"),
        format!("{capability} is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call"),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

#[test]
fn denied_window_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("window-list-gate");
    let mut app = gated_app(&root);

    assert_denied_windows(&mut app, "window.list", Value::Null);
    assert_eq!(app.windows.len(), 1);
    assert_eq!(app.windows.active(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_window_get_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("window-get-gate");
    let mut app = gated_app(&root);

    assert_denied_windows(&mut app, "window.get", json!({ "window": 1 }));
    assert_eq!(app.windows.len(), 1);
    assert_eq!(app.windows.active(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_window_open_through_the_host_gate_leaves_the_layout_unchanged() {
    let root = temp_dir("window-open-gate");
    let mut app = gated_app(&root);

    assert_denied_windows(
        &mut app,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    );
    assert_eq!(app.windows.len(), 1);
    assert_eq!(app.windows.active(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_window_focus_through_the_host_gate_keeps_the_active_window() {
    let root = temp_dir("window-focus-gate");
    let mut app = split_app_without_grant(&root);

    assert_denied_windows(&mut app, "window.focus", json!({ "window": 1 }));
    assert_eq!(app.windows.active(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_window_close_through_the_host_gate_keeps_the_split_open() {
    let root = temp_dir("window-close-gate");
    let mut app = split_app_without_grant(&root);

    assert_denied_windows(
        &mut app,
        "window.close",
        json!({ "window": 2, "force": true }),
    );
    assert_eq!(app.windows.len(), 2);
    assert_eq!(app.windows.active(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn window_open_succeeds_after_a_denied_attempt() {
    let root = temp_dir("window-open-recovery");
    let mut app = gated_app(&root);
    assert_denied_windows(
        &mut app,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    );
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "window.open",
        json!({ "buffer": 1, "direction": "vertical" }),
    );
    assert!(redraw);
    assert_eq!(app.windows.len(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn window_focus_succeeds_after_a_denied_attempt() {
    let root = temp_dir("window-focus-recovery");
    let mut app = split_app_without_grant(&root);
    assert_denied_windows(&mut app, "window.focus", json!({ "window": 1 }));
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);

    let redraw =
        app.handle_plugin_host_request(PLUGIN, Value::Null, "window.focus", json!({ "window": 1 }));
    assert!(redraw);
    assert_eq!(app.windows.active(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn window_close_succeeds_after_a_denied_attempt() {
    let root = temp_dir("window-close-recovery");
    let mut app = split_app_without_grant(&root);
    assert_denied_windows(
        &mut app,
        "window.close",
        json!({ "window": 2, "force": true }),
    );
    grant(&mut app, Capability::EditorWindows, Scope::Unscoped);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "window.close",
        json!({ "window": 2, "force": false }),
    );
    assert!(redraw);
    assert_eq!(app.windows.len(), 1);
    fs::remove_dir_all(root).unwrap();
}
