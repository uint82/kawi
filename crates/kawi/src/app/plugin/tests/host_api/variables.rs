use std::fs;
use std::path::Path;

use kawi_plugin::{Variable, INVALID_PARAMS, MAX_PLUGIN_VARIABLES};
use serde_json::{json, Value};

use super::{app, request, PLUGIN};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

fn gated_app(root: &Path) -> App {
    write_manifest(root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(root);
    app
}

fn assert_denied_variables(app: &App, before: &[String], redraw: bool) {
    assert!(!redraw);
    let mut expected = before.to_vec();
    expected.extend([
        "denied editor.variables".to_string(),
        "editor.variables is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

fn set_plugin_variable(app: &mut App, plugin: &str, key: &str, value: Value) {
    app.handle_plugin_request(
        plugin,
        "variable.set",
        json!({ "target": { "scope": "plugin" }, "key": key, "value": value }),
    )
    .expect("set plugin variable");
}

fn get_plugin_variable(app: &mut App, plugin: &str, key: &str) -> Value {
    app.handle_plugin_request(
        plugin,
        "variable.get",
        json!({ "target": { "scope": "plugin" }, "key": key }),
    )
    .expect("get plugin variable")
}

fn plugin_variables(app: &mut App, plugin: &str) -> Vec<Variable> {
    let value = app
        .handle_plugin_request(
            plugin,
            "variable.list",
            json!({ "target": { "scope": "plugin" } }),
        )
        .expect("list plugin variables");
    serde_json::from_value(value).expect("plugin variables")
}

#[test]
fn denied_variable_set_through_the_host_gate_leaves_the_value_unchanged() {
    let root = temp_dir("variable-set-gate");
    let mut app = gated_app(&root);
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!(1));
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "variable.set",
        json!({ "target": { "scope": "plugin" }, "key": "alpha", "value": 2 }),
    );

    assert_denied_variables(&app, &before, redraw);
    assert_eq!(get_plugin_variable(&mut app, PLUGIN, "alpha"), json!(1));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_variable_delete_through_the_host_gate_leaves_the_variable() {
    let root = temp_dir("variable-delete-gate");
    let mut app = gated_app(&root);
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!(1));
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "variable.delete",
        json!({ "target": { "scope": "plugin" }, "key": "alpha" }),
    );

    assert_denied_variables(&app, &before, redraw);
    assert_eq!(get_plugin_variable(&mut app, PLUGIN, "alpha"), json!(1));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_variable_get_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("variable-get-gate");
    let mut app = gated_app(&root);
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!("private"));
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "variable.get",
        json!({ "target": { "scope": "plugin" }, "key": "alpha" }),
    );

    assert_denied_variables(&app, &before, redraw);
    assert_eq!(
        get_plugin_variable(&mut app, PLUGIN, "alpha"),
        json!("private")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_variable_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("variable-list-gate");
    let mut app = gated_app(&root);
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!("private"));
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "variable.list",
        json!({ "target": { "scope": "plugin" } }),
    );

    assert_denied_variables(&app, &before, redraw);
    assert_eq!(plugin_variables(&mut app, PLUGIN).len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_read_or_list_owner_plugin_variables() {
    let mut app = app();
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!("owner"));

    assert_eq!(get_plugin_variable(&mut app, "other", "alpha"), Value::Null);
    assert!(plugin_variables(&mut app, "other").is_empty());
    assert_eq!(
        get_plugin_variable(&mut app, PLUGIN, "alpha"),
        json!("owner")
    );
}

#[test]
fn another_plugin_writes_and_deletes_only_its_own_plugin_variables() {
    let mut app = app();
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!(1));
    let deleted = app
        .handle_plugin_request(
            "other",
            "variable.delete",
            json!({ "target": { "scope": "plugin" }, "key": "alpha" }),
        )
        .expect("delete owner variable");
    assert_eq!(deleted, Value::Bool(false));

    set_plugin_variable(&mut app, "other", "alpha", json!(2));
    assert_eq!(get_plugin_variable(&mut app, PLUGIN, "alpha"), json!(1));
    assert_eq!(get_plugin_variable(&mut app, "other", "alpha"), json!(2));

    let deleted = app
        .handle_plugin_request(
            "other",
            "variable.delete",
            json!({ "target": { "scope": "plugin" }, "key": "alpha" }),
        )
        .expect("delete own variable");
    assert_eq!(deleted, Value::Bool(true));
    assert!(plugin_variables(&mut app, "other").is_empty());
    assert_eq!(get_plugin_variable(&mut app, PLUGIN, "alpha"), json!(1));
}

#[test]
fn variable_set_recovers_after_deleting_at_the_plugin_limit() {
    let mut app = app();
    for index in 0..MAX_PLUGIN_VARIABLES {
        set_plugin_variable(&mut app, PLUGIN, &format!("key-{index}"), json!(index));
    }

    let error = request(
        &mut app,
        "variable.set",
        json!({ "target": { "scope": "plugin" }, "key": "overflow", "value": 0 }),
    )
    .expect_err("set at limit");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(
        plugin_variables(&mut app, PLUGIN).len(),
        MAX_PLUGIN_VARIABLES
    );

    let deleted = request(
        &mut app,
        "variable.delete",
        json!({ "target": { "scope": "plugin" }, "key": "key-0" }),
    )
    .expect("delete at limit");
    assert_eq!(deleted, Value::Bool(true));
    set_plugin_variable(&mut app, PLUGIN, "replacement", json!(7));

    let variables = plugin_variables(&mut app, PLUGIN);
    assert_eq!(variables.len(), MAX_PLUGIN_VARIABLES);
    assert!(variables
        .iter()
        .any(|variable| variable.key == "replacement" && variable.value == json!(7)));
}

#[test]
fn stopping_a_plugin_clears_only_its_plugin_variables() {
    let mut app = app();
    set_plugin_variable(&mut app, PLUGIN, "alpha", json!(1));
    set_plugin_variable(&mut app, "other", "alpha", json!(2));
    let shared = [
        (json!({ "scope": "global" }), json!(3)),
        (json!({ "scope": "buffer", "buffer": 1 }), json!(4)),
        (json!({ "scope": "window", "window": 1 }), json!(5)),
    ];
    for (target, value) in &shared {
        request(
            &mut app,
            "variable.set",
            json!({ "target": target, "key": "shared", "value": value }),
        )
        .expect("set shared variable");
    }

    app.plugins.stop_plugin(PLUGIN);

    assert!(plugin_variables(&mut app, PLUGIN).is_empty());
    assert_eq!(get_plugin_variable(&mut app, PLUGIN, "alpha"), Value::Null);
    let deleted = request(
        &mut app,
        "variable.delete",
        json!({ "target": { "scope": "plugin" }, "key": "alpha" }),
    )
    .expect("delete cleared variable");
    assert_eq!(deleted, Value::Bool(false));
    assert_eq!(get_plugin_variable(&mut app, "other", "alpha"), json!(2));
    for (target, expected) in &shared {
        let value = request(
            &mut app,
            "variable.get",
            json!({ "target": target, "key": "shared" }),
        )
        .expect("get shared variable");
        assert_eq!(value, *expected);
    }
}
