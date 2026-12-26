use std::fs;

use kawi_plugin::Capability;
use serde_json::json;

use super::super::PLUGIN;
use super::{assert_only_denial_logged, catalog_app, outer_request, restore, revoke};
use crate::app::plugin::tests::common::temp_dir;

#[test]
fn denied_ui_message_through_the_host_gate_displays_no_message() {
    let root = temp_dir("ui-message-gate");
    let mut app = catalog_app(&root, &[Capability::UiMessage]);
    let grants = revoke(&mut app, Capability::UiMessage);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.message", json!({"message": "blocked"}));

    assert!(!redraw);
    assert_eq!(app.last_message(), None);
    assert_only_denial_logged(&app, &before, "ui.message");
    restore(&mut app, grants);
    let redraw = outer_request(&mut app, "ui.message", json!({"message": "allowed"}));
    assert!(redraw);
    assert_eq!(app.last_message(), Some("allowed"));
    fs::remove_dir_all(root).unwrap();
}
