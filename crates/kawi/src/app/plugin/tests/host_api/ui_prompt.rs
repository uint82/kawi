use std::fs;
use std::path::Path;

use kawi_plugin::load_catalog;
use serde_json::{json, Value};

use super::{app, PLUGIN};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

fn gated_app(root: &Path) -> App {
    write_manifest(root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = load_catalog(root);
    app
}

fn assert_denied_ui_request(capability: &str, method: &str, params: Value) {
    let root = temp_dir("ui-prompt-gate");
    let mut app = gated_app(&root);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(PLUGIN, json!(1), method, params);

    assert!(!redraw);
    assert!(!app.plugin_ui.has_prompt());
    let mut expected = before;
    expected.extend([
        format!("denied {capability}"),
        format!("{capability} is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call"),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_ui_confirm_through_the_host_gate_opens_no_prompt() {
    assert_denied_ui_request("ui.prompt", "ui.confirm", json!({ "title": "Continue" }));
}

#[test]
fn denied_ui_input_through_the_host_gate_opens_no_prompt() {
    assert_denied_ui_request("ui.prompt", "ui.input", json!({ "title": "Name" }));
}

#[test]
fn denied_ui_select_through_the_host_gate_opens_no_prompt() {
    assert_denied_ui_request(
        "ui.prompt",
        "ui.select",
        json!({ "title": "Pick", "options": ["alpha", "beta"] }),
    );
}

#[test]
fn denied_ui_picker_through_the_host_gate_opens_no_prompt() {
    assert_denied_ui_request(
        "ui.picker",
        "ui.picker",
        json!({
            "title": "Pick",
            "items": [{"id": "a", "label": "Alpha"}],
        }),
    );
}
