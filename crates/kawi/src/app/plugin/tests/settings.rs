use std::fs;
use std::path::Path;

use kawi_plugin::INVALID_PARAMS;
use serde_json::{json, Value};

use super::common::{
    app, configurable_plugin, load_plugins, load_settings_plugin, manifest, temp_dir,
    write_manifest, CONFIGURABLE_PLUGIN,
};
use crate::app::App;

const PLUGIN: &str = CONFIGURABLE_PLUGIN;
const OTHER_PLUGIN: &str = "other";

fn get(app: &mut App, key: &str) -> Option<Value> {
    get_for(app, PLUGIN, key)
}

fn get_for(app: &mut App, plugin: &str, key: &str) -> Option<Value> {
    let value = app
        .handle_plugin_request(plugin, "config.get", json!({ "key": key }))
        .expect("config.get")["value"]
        .clone();
    (!value.is_null()).then_some(value)
}

fn list(app: &mut App) -> Vec<(String, Value)> {
    list_for(app, PLUGIN)
}

fn list_for(app: &mut App, plugin: &str) -> Vec<(String, Value)> {
    let value = app
        .handle_plugin_request(plugin, "config.list", Value::Null)
        .expect("config.list");
    value["settings"]
        .as_array()
        .expect("settings")
        .iter()
        .map(|setting| {
            (
                setting["key"].as_str().expect("key").to_string(),
                setting["value"].clone(),
            )
        })
        .collect()
}

fn load_isolated_plugins(root: &Path) -> App {
    configurable_plugin(root);
    write_manifest(
        root,
        OTHER_PLUGIN,
        "0.1.0",
        r#"
[settings.size]
type = "integer"
default = 99

[settings.secret]
type = "string"
default = "other-default"
"#,
    );
    fs::write(
        root.join("plugins.toml"),
        "[configurable]\nmode = \"dark\"\nsize = 4\n\n[other]\nsecret = \"other-secret\"\nsize = 7\n",
    )
    .unwrap();
    let mut app = app();
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app
}

#[test]
fn gets_defaults_and_missing_values() {
    let root = temp_dir("config-get");
    let mut app = load_settings_plugin(&root);
    assert_eq!(get(&mut app, "size"), Some(json!(10)));
    assert_eq!(get(&mut app, "mode"), Some(json!("auto")));
    assert_eq!(get(&mut app, "missing"), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn applies_user_values_and_lists_them_sorted() {
    let root = temp_dir("config-list");
    fs::write(
        root.join("plugins.toml"),
        "[configurable]\nmode = \"dark\"\nsize = 4\n",
    )
    .unwrap();
    let mut app = load_settings_plugin(&root);
    assert_eq!(get(&mut app, "size"), Some(json!(4)));
    assert_eq!(
        list(&mut app),
        vec![
            ("mode".to_string(), json!("dark")),
            ("size".to_string(), json!(4)),
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_get_reads_only_the_calling_plugins_settings() {
    let root = temp_dir("config-get-isolation");
    let mut app = load_isolated_plugins(&root);
    assert_eq!(get_for(&mut app, PLUGIN, "size"), Some(json!(4)));
    assert_eq!(get_for(&mut app, PLUGIN, "secret"), None);
    assert_eq!(get_for(&mut app, OTHER_PLUGIN, "size"), Some(json!(7)));
    assert_eq!(
        get_for(&mut app, OTHER_PLUGIN, "secret"),
        Some(json!("other-secret"))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_list_contains_only_the_calling_plugins_settings() {
    let root = temp_dir("config-list-isolation");
    let mut app = load_isolated_plugins(&root);
    assert_eq!(
        list_for(&mut app, PLUGIN),
        vec![
            ("mode".to_string(), json!("dark")),
            ("size".to_string(), json!(4)),
        ]
    );
    assert_eq!(
        list_for(&mut app, OTHER_PLUGIN),
        vec![
            ("secret".to_string(), json!("other-secret")),
            ("size".to_string(), json!(7)),
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reloads_changed_settings_without_restarting_the_plugin() {
    let root = temp_dir("config-reload");
    let mut app = load_settings_plugin(&root);
    assert_eq!(get(&mut app, "size"), Some(json!(10)));
    fs::write(root.join("plugins.toml"), "[configurable]\nsize = 7\n").unwrap();
    assert_eq!(get(&mut app, "size"), Some(json!(7)));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_list_reflects_changed_settings_without_restarting_the_plugin() {
    let root = temp_dir("config-list-reload");
    let mut app = load_settings_plugin(&root);
    assert_eq!(
        list(&mut app),
        vec![
            ("mode".to_string(), json!("auto")),
            ("size".to_string(), json!(10)),
        ]
    );
    fs::write(root.join("plugins.toml"), "[configurable]\nsize = 7\n").unwrap();
    assert_eq!(
        list(&mut app),
        vec![
            ("mode".to_string(), json!("auto")),
            ("size".to_string(), json!(7)),
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn inspect_lists_declared_settings() {
    let root = temp_dir("config-inspect");
    let mut app = load_settings_plugin(&root);
    app.handle_plugin_command("inspect configurable");
    let lines = app.pager.as_ref().expect("pager");
    assert!(
        lines.iter().any(|line| line == "settings: mode, size"),
        "{lines:?}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_values_fall_back_and_are_logged() {
    let root = temp_dir("config-invalid");
    configurable_plugin(&root);
    fs::write(root.join("plugins.toml"), "[configurable]\nsize = 0\n").unwrap();
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(
        warnings.iter().any(|warning| warning.contains("size")),
        "{warnings:?}"
    );
    assert_eq!(get(&mut app, "size"), Some(json!(10)));
    fs::write(
        root.join("plugins.toml"),
        "[configurable]\nsize = 0\nmode = \"dark\"\n",
    )
    .unwrap();
    assert_eq!(get(&mut app, "size"), Some(json!(10)));
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line.contains("size")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugins_without_settings_return_empty_values() {
    let root = temp_dir("config-none");
    manifest(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    assert_eq!(
        app.handle_plugin_request("echo", "config.list", Value::Null)
            .expect("config.list"),
        json!({ "settings": [] })
    );
    assert_eq!(
        app.handle_plugin_request("echo", "config.get", json!({ "key": "missing" }))
            .expect("config.get"),
        json!({ "value": null })
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_invalid_setting_keys() {
    let root = temp_dir("config-key");
    let mut app = load_settings_plugin(&root);
    for key in ["", &"x".repeat(65), "Bad", "with space"] {
        let error = app
            .handle_plugin_request(PLUGIN, "config.get", json!({ "key": key }))
            .expect_err(key);
        assert_eq!(error.code, INVALID_PARAMS);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_setting_keys_leave_settings_unchanged() {
    let root = temp_dir("config-key-no-effect");
    let mut app = load_isolated_plugins(&root);
    let before = list_for(&mut app, PLUGIN);
    let logs = app.plugins.logs(PLUGIN);
    let error = app
        .handle_plugin_request(PLUGIN, "config.get", json!({ "key": "Bad" }))
        .expect_err("invalid setting key");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(list_for(&mut app, PLUGIN), before);
    assert_eq!(app.plugins.logs(PLUGIN), logs);
    fs::remove_dir_all(root).unwrap();
}
