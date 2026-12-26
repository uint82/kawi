use std::fs;

use kawi_plugin::Capability;
use serde_json::{json, Value};

use super::super::{request, PLUGIN};
use super::{assert_only_denial_logged, catalog_app, outer_request, restore, revoke};
use crate::app::plugin::tests::common::temp_dir;
use crate::app::App;

fn open_panel(app: &mut App, focus: bool) -> u64 {
    request(
        app,
        "ui.panel_open",
        json!({
            "title": "Index",
            "focus": focus,
            "lines": [{"text": "one"}],
        }),
    )
    .expect("open panel")
    .get("panel")
    .and_then(Value::as_u64)
    .expect("panel id")
}

#[test]
fn denied_ui_panel_open_through_the_host_gate_opens_no_panel() {
    let root = temp_dir("ui-panel-open-gate");
    let mut app = catalog_app(&root, &[Capability::UiPanel]);
    let grants = revoke(&mut app, Capability::UiPanel);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.panel_open",
        json!({"title": "Blocked", "focus": true, "lines": []}),
    );

    assert!(!redraw);
    assert!(app.plugin_panel_view().is_none());
    assert!(app.plugin_panel.focused_id().is_none());
    assert_only_denial_logged(&app, &before, "ui.panel");
    restore(&mut app, grants);
    let id = open_panel(&mut app, true);
    assert_eq!(id, 1);
    assert!(app.plugin_panel_view().is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_panel_update_through_the_host_gate_keeps_the_panel() {
    let root = temp_dir("ui-panel-update-gate");
    let mut app = catalog_app(&root, &[Capability::UiPanel]);
    let id = open_panel(&mut app, false);
    let grants = revoke(&mut app, Capability::UiPanel);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(
        &mut app,
        "ui.panel_update",
        json!({"panel": id, "title": "Blocked", "lines": []}),
    );

    assert!(!redraw);
    let view = app.plugin_panel_view().expect("panel view");
    assert_eq!(view.title, "Index");
    assert_eq!(view.lines.len(), 1);
    assert_eq!(view.lines[0].text, "one");
    assert_only_denial_logged(&app, &before, "ui.panel");
    restore(&mut app, grants);
    let redraw = outer_request(
        &mut app,
        "ui.panel_update",
        json!({"panel": id, "title": "Allowed"}),
    );
    assert!(redraw);
    assert_eq!(
        app.plugin_panel_view().expect("panel view").title,
        "Allowed"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_panel_focus_through_the_host_gate_keeps_the_focus() {
    let root = temp_dir("ui-panel-focus-gate");
    let mut app = catalog_app(&root, &[Capability::UiPanel]);
    let id = open_panel(&mut app, false);
    let grants = revoke(&mut app, Capability::UiPanel);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.panel_focus", json!({"panel": id}));

    assert!(!redraw);
    assert!(app.plugin_panel.focused_id().is_none());
    assert!(!app.plugin_panel_view().expect("panel view").focused);
    assert_only_denial_logged(&app, &before, "ui.panel");
    restore(&mut app, grants);
    let redraw = outer_request(&mut app, "ui.panel_focus", json!({"panel": id}));
    assert!(redraw);
    assert_eq!(app.plugin_panel.focused_id(), Some(id));
    assert!(app.plugin_panel_view().expect("panel view").focused);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_panel_close_through_the_host_gate_keeps_the_panel() {
    let root = temp_dir("ui-panel-close-gate");
    let mut app = catalog_app(&root, &[Capability::UiPanel]);
    let id = open_panel(&mut app, true);
    let grants = revoke(&mut app, Capability::UiPanel);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.panel_close", json!({"panel": id}));

    assert!(!redraw);
    assert!(app.plugin_panel_view().is_some());
    assert_eq!(app.plugin_panel.focused_id(), Some(id));
    assert_only_denial_logged(&app, &before, "ui.panel");
    restore(&mut app, grants);
    let redraw = outer_request(&mut app, "ui.panel_close", json!({"panel": id}));
    assert!(redraw);
    assert!(app.plugin_panel_view().is_none());
    assert!(app.plugin_panel.focused_id().is_none());
    fs::remove_dir_all(root).unwrap();
}
