use std::fs;

use kawi_plugin::{Capability, DecorationStyle, SetStatuslineParams, StatuslineSegment};
use serde_json::Value;

use super::super::{request, PLUGIN};
use super::{assert_only_denial_logged, catalog_app, outer_request, restore, revoke};
use crate::app::plugin::tests::common::temp_dir;

fn statusline_params(text: &str) -> Value {
    serde_json::to_value(SetStatuslineParams {
        segments: vec![StatuslineSegment {
            text: text.to_string(),
            style: DecorationStyle::Info,
            priority: 0,
        }],
    })
    .unwrap()
}

#[test]
fn denied_ui_statusline_through_the_host_gate_keeps_the_segments() {
    let root = temp_dir("ui-statusline-gate");
    let mut app = catalog_app(&root, &[Capability::UiStatusline]);
    request(&mut app, "ui.set_statusline", statusline_params("kept"))
        .expect("set baseline statusline");
    let grants = revoke(&mut app, Capability::UiStatusline);
    let before = app.plugins.logs(PLUGIN);

    let redraw = outer_request(&mut app, "ui.set_statusline", statusline_params("blocked"));

    assert!(!redraw);
    assert_eq!(app.plugin_statusline.segments()[0].text, "kept");
    assert_only_denial_logged(&app, &before, "ui.statusline");
    restore(&mut app, grants);
    let redraw = outer_request(&mut app, "ui.set_statusline", statusline_params("allowed"));
    assert!(redraw);
    assert_eq!(app.plugin_statusline.segments()[0].text, "allowed");
    fs::remove_dir_all(root).unwrap();
}
