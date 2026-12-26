use std::fs;

use kawi_plugin::Capability;
use serde_json::json;

use super::super::{request, PLUGIN};
use super::{assert_only_denial_logged, catalog_app, outer_request, restore, revoke};
use crate::app::plugin::tests::common::temp_dir;
use crate::app::App;

const PROGRESS_TEXT: &str = "Index: working 50% [plugin.cancel]";

fn started_progress(app: &mut App) -> u64 {
    request(
        app,
        "ui.progress_start",
        json!({"title": "Index", "message": "working", "fraction": 0.5}),
    )
    .expect("start progress")
    .get("id")
    .and_then(serde_json::Value::as_u64)
    .expect("progress id")
}

#[test]
fn denied_ui_progress_start_through_the_host_gate_starts_no_progress() {
    let root = temp_dir("ui-progress-start-gate");
    let mut app = catalog_app(&root, &[Capability::UiProgress]);
    let grants = revoke(&mut app, Capability::UiProgress);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.progress_start",
        json!({"title": "Index", "message": "working", "fraction": 0.5}),
    );

    assert!(!redraw);
    assert!(app.plugin_ui.progress_text().is_none());
    assert_only_denial_logged(&app, &before, "ui.progress");
    restore(&mut app, grants);
    let id = started_progress(&mut app);
    assert_eq!(id, 1);
    assert_eq!(
        app.plugin_ui.progress_text().as_deref(),
        Some(PROGRESS_TEXT)
    );
    request(&mut app, "ui.progress_finish", json!({"id": id})).expect("finish progress");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_progress_update_through_the_host_gate_keeps_the_progress() {
    let root = temp_dir("ui-progress-update-gate");
    let mut app = catalog_app(&root, &[Capability::UiProgress]);
    let id = started_progress(&mut app);
    let grants = revoke(&mut app, Capability::UiProgress);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.progress_update",
        json!({"id": id, "message": "blocked", "fraction": 0.9}),
    );

    assert!(!redraw);
    assert_eq!(
        app.plugin_ui.progress_text().as_deref(),
        Some(PROGRESS_TEXT)
    );
    assert_only_denial_logged(&app, &before, "ui.progress");
    restore(&mut app, grants);
    request(
        &mut app,
        "ui.progress_update",
        json!({"id": id, "message": "updated", "fraction": 0.75}),
    )
    .expect("update progress");
    assert_eq!(
        app.plugin_ui.progress_text().as_deref(),
        Some("Index: updated 75% [plugin.cancel]")
    );
    request(&mut app, "ui.progress_finish", json!({"id": id})).expect("finish progress");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_progress_finish_through_the_host_gate_keeps_the_progress() {
    let root = temp_dir("ui-progress-finish-gate");
    let mut app = catalog_app(&root, &[Capability::UiProgress]);
    let id = started_progress(&mut app);
    let grants = revoke(&mut app, Capability::UiProgress);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.progress_finish", json!({"id": id}));

    assert!(!redraw);
    assert_eq!(
        app.plugin_ui.progress_text().as_deref(),
        Some(PROGRESS_TEXT)
    );
    assert_only_denial_logged(&app, &before, "ui.progress");
    restore(&mut app, grants);
    request(&mut app, "ui.progress_finish", json!({"id": id})).expect("finish progress");
    assert!(app.plugin_ui.progress_text().is_none());
    fs::remove_dir_all(root).unwrap();
}
