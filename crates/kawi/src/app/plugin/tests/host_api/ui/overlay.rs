use std::fs;

use kawi_plugin::{Capability, OVERLAY_NOT_FOUND};
use serde_json::{json, Value};

use super::super::{request, PLUGIN};
use super::{assert_only_denial_logged, catalog_app, outer_request, restore, revoke};
use crate::app::plugin::tests::common::temp_dir;
use crate::app::App;

fn open_overlay(app: &mut App, title: &str, focus: bool) -> u64 {
    request(
        app,
        "ui.overlay_open",
        json!({"title": title, "focus": focus, "lines": []}),
    )
    .expect("open overlay")
    .get("overlay")
    .and_then(Value::as_u64)
    .expect("overlay id")
}

#[test]
fn denied_ui_overlay_open_through_the_host_gate_opens_no_overlay() {
    let root = temp_dir("ui-overlay-open-gate");
    let mut app = catalog_app(&root, &[Capability::UiOverlay]);
    let grants = revoke(&mut app, Capability::UiOverlay);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.overlay_open",
        json!({"title": "Blocked", "focus": true, "lines": []}),
    );

    assert!(!redraw);
    assert!(app.plugin_overlays.view().is_none());
    assert!(!app.plugin_ui.has_foreground());
    assert_only_denial_logged(&app, &before, "ui.overlay");
    restore(&mut app, grants);
    let id = open_overlay(&mut app, "Allowed", true);
    assert_eq!(id, 1);
    assert!(app.plugin_overlays.view().is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_overlay_update_through_the_host_gate_keeps_the_overlay() {
    let root = temp_dir("ui-overlay-update-gate");
    let mut app = catalog_app(&root, &[Capability::UiOverlay]);
    let id = open_overlay(&mut app, "Before", true);
    let grants = revoke(&mut app, Capability::UiOverlay);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.overlay_update",
        json!({"overlay": id, "title": "Blocked", "focus": false}),
    );

    assert!(!redraw);
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Before");
    assert!(view.focus);
    assert!(app.plugin_ui.has_overlay_focus(id));
    assert_only_denial_logged(&app, &before, "ui.overlay");
    restore(&mut app, grants);
    let redraw = outer_request(
        &mut app,
        "ui.overlay_update",
        json!({"overlay": id, "title": "Allowed"}),
    );
    assert!(redraw);
    assert_eq!(
        app.plugin_overlays.view().expect("overlay view").title,
        "Allowed"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_overlay_close_through_the_host_gate_keeps_the_overlay() {
    let root = temp_dir("ui-overlay-close-gate");
    let mut app = catalog_app(&root, &[Capability::UiOverlay]);
    let id = open_overlay(&mut app, "Results", true);
    let grants = revoke(&mut app, Capability::UiOverlay);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.overlay_close", json!({"overlay": id}));

    assert!(!redraw);
    assert_eq!(
        app.plugin_overlays.view().expect("overlay view").title,
        "Results"
    );
    assert!(app.plugin_ui.has_overlay_focus(id));
    assert_only_denial_logged(&app, &before, "ui.overlay");
    restore(&mut app, grants);
    let redraw = outer_request(&mut app, "ui.overlay_close", json!({"overlay": id}));
    assert!(redraw);
    assert!(app.plugin_overlays.view().is_none());
    assert!(!app.plugin_ui.has_foreground());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ui_overlay_wait_does_not_request_a_redraw() {
    let root = temp_dir("ui-overlay-wait-redraw");
    let mut app = catalog_app(&root, &[Capability::UiOverlay]);
    let id = open_overlay(&mut app, "Results", true);

    let redraw =
        app.handle_plugin_host_request(PLUGIN, json!(1), "ui.overlay_wait", json!({"overlay": id}));

    assert!(!redraw);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_overlay_wait_through_the_host_gate_consumes_no_event() {
    let root = temp_dir("ui-overlay-wait-gate");
    let mut app = catalog_app(&root, &[Capability::UiOverlay]);
    let id = open_overlay(&mut app, "Results", true);
    request(&mut app, "ui.overlay_close", json!({"overlay": id})).expect("close overlay");
    let grants = revoke(&mut app, Capability::UiOverlay);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.overlay_wait", json!({"overlay": id}));

    assert!(!redraw);
    assert_only_denial_logged(&app, &before, "ui.overlay");
    restore(&mut app, grants);
    let event = app
        .handle_plugin_prompt_request(PLUGIN, &json!(7), "ui.overlay_wait", json!({"overlay": id}))
        .expect("wait result")
        .expect("closed event");
    assert_eq!(event["kind"], "closed");
    assert_eq!(event["value"], "plugin");
    let error = app
        .handle_plugin_prompt_request(PLUGIN, &json!(8), "ui.overlay_wait", json!({"overlay": id}))
        .expect("stale wait")
        .unwrap_err();
    assert_eq!(error.code, OVERLAY_NOT_FOUND);
    fs::remove_dir_all(root).unwrap();
}
