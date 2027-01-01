use std::fs;

use serde_json::{json, Value};

use super::{app, temp_dir, write_manifest, PLUGIN};

fn assert_denied_options_request_logs_only_denial(method: &str, params: Value) {
    let root = temp_dir("options-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    let mut expected_logs = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, method, params);

    assert!(!redraw);
    expected_logs.extend([
        "denied options.read".to_string(),
        "options.read is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected_logs);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_options_get_through_the_host_gate_logs_only_the_denial() {
    assert_denied_options_request_logs_only_denial("options.get", json!({ "name": "number" }));
}

#[test]
fn denied_options_list_through_the_host_gate_logs_only_the_denial() {
    assert_denied_options_request_logs_only_denial("options.list", json!({ "prefix": "number" }));
}
