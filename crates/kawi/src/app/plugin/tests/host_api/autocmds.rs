use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use kawi_plugin::{
    Capability, EffectiveCapabilities, RegisteredAutocmd, Scope, CAPABILITY_DENIED, INVALID_PARAMS,
    MAX_PLUGIN_AUTOCMDS,
};
use serde_json::{json, Value};

use super::{app, request, PLUGIN};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

const OTHER: &str = "other";

fn gated_app(root: &Path) -> App {
    write_manifest(root, PLUGIN, "0.1.0", "");
    write_manifest(root, OTHER, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(root);
    app
}

fn grant_autocmds(app: &mut App, plugin: &str) {
    let mut grants = app.plugins.capabilities.snapshot();
    grants.insert(
        plugin.to_string(),
        EffectiveCapabilities {
            granted: BTreeMap::from([(Capability::EditorAutocmds, Scope::Unscoped)]),
        },
    );
    app.plugins.capabilities.replace(grants);
}

fn revoke_autocmds(app: &mut App, plugin: &str) {
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut(plugin)
        .expect("plugin grants")
        .granted
        .remove(&Capability::EditorAutocmds);
    app.plugins.capabilities.replace(grants);
}

fn register_user(app: &mut App, plugin: &str, pattern: Option<&str>) -> RegisteredAutocmd {
    let mut params = json!({ "event": "user" });
    if let Some(pattern) = pattern {
        params["pattern"] = json!(pattern);
    }
    let value = app
        .handle_plugin_request(plugin, "autocmd.register", params)
        .expect("register autocmd");
    serde_json::from_value(value).expect("registered autocmd")
}

fn autocmds(app: &mut App, plugin: &str) -> Vec<RegisteredAutocmd> {
    let value = app
        .handle_plugin_request(plugin, "autocmd.list", Value::Null)
        .expect("list autocmds");
    serde_json::from_value(value).expect("registered autocmds")
}

fn assert_denied(app: &mut App, method: &str, params: Value) {
    let before = app.plugins.logs(PLUGIN);
    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, method, params);
    assert!(!redraw);
    let mut expected = before;
    expected.extend([
        "denied editor.autocmds".to_string(),
        "editor.autocmds is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

#[test]
fn lists_only_the_calling_plugins_autocmds() {
    let root = temp_dir("autocmd-list-scope");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    grant_autocmds(&mut app, OTHER);
    let owner = register_user(&mut app, PLUGIN, Some("owner"));
    let other = register_user(&mut app, OTHER, Some("other"));

    assert_eq!(owner.event, "user");
    assert_eq!(owner.pattern.as_deref(), Some("owner"));
    assert!(!owner.once);
    assert_eq!(autocmds(&mut app, PLUGIN), vec![owner]);
    assert_eq!(autocmds(&mut app, OTHER), vec![other]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clearing_autocmds_removes_only_the_calling_plugins_registrations() {
    let root = temp_dir("autocmd-clear-scope");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    grant_autocmds(&mut app, OTHER);
    register_user(&mut app, PLUGIN, None);
    let other = register_user(&mut app, OTHER, None);

    let cleared = request(&mut app, "autocmd.clear", Value::Null).expect("clear autocmds");

    assert_eq!(cleared, Value::Null);
    assert!(autocmds(&mut app, PLUGIN).is_empty());
    assert_eq!(autocmds(&mut app, OTHER), vec![other]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejected_autocmd_registrations_leave_the_registry_unchanged() {
    let root = temp_dir("autocmd-register-reject");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);

    for (params, code) in [
        (json!({ "event": "file_saved" }), CAPABILITY_DENIED),
        (json!({ "event": "not_an_event" }), INVALID_PARAMS),
        (
            json!({ "event": "user", "pattern": "*.rs,,*.toml" }),
            INVALID_PARAMS,
        ),
    ] {
        let error = request(&mut app, "autocmd.register", params).expect_err("rejected");
        assert_eq!(error.code, code);
    }

    assert!(app.plugins.registered_autocmds(PLUGIN).is_empty());
    assert_eq!(register_user(&mut app, PLUGIN, None).id, 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn autocmd_registration_recovers_after_removing_one_at_the_plugin_limit() {
    let root = temp_dir("autocmd-limit");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    for _ in 0..MAX_PLUGIN_AUTOCMDS {
        register_user(&mut app, PLUGIN, None);
    }

    let error =
        request(&mut app, "autocmd.register", json!({ "event": "user" })).expect_err("over limit");
    assert_eq!(error.code, INVALID_PARAMS);
    let registered = autocmds(&mut app, PLUGIN);
    assert_eq!(registered.len(), MAX_PLUGIN_AUTOCMDS);

    let first = registered[0].id;
    let removed =
        request(&mut app, "autocmd.remove", json!({ "id": first })).expect("remove at limit");
    assert_eq!(removed, Value::Null);
    let replacement = register_user(&mut app, PLUGIN, None);

    assert_eq!(replacement.id, MAX_PLUGIN_AUTOCMDS as u64);
    let registered = autocmds(&mut app, PLUGIN);
    assert_eq!(registered.len(), MAX_PLUGIN_AUTOCMDS);
    assert!(registered.contains(&replacement));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn removing_unknown_or_another_plugins_autocmd_is_rejected_without_change() {
    let root = temp_dir("autocmd-remove-owner");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    grant_autocmds(&mut app, OTHER);
    let owner = register_user(&mut app, PLUGIN, None);
    let other = register_user(&mut app, OTHER, None);

    let error = app
        .handle_plugin_request(OTHER, "autocmd.remove", json!({ "id": owner.id }))
        .expect_err("wrong owner");
    assert_eq!(error.code, INVALID_PARAMS);
    let error =
        request(&mut app, "autocmd.remove", json!({ "id": 99 })).expect_err("unknown autocmd");
    assert_eq!(error.code, INVALID_PARAMS);

    assert_eq!(autocmds(&mut app, PLUGIN), vec![owner]);
    assert_eq!(autocmds(&mut app, OTHER), vec![other]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_a_plugin_clears_only_its_autocmds() {
    let root = temp_dir("autocmd-stop-cleanup");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    grant_autocmds(&mut app, OTHER);
    register_user(&mut app, PLUGIN, None);
    let other = register_user(&mut app, OTHER, None);

    app.plugins.stop_plugin(PLUGIN);

    assert!(app.plugins.registered_autocmds(PLUGIN).is_empty());
    assert_eq!(app.plugins.registered_autocmds(OTHER), vec![other]);
    fs::remove_dir_all(root).unwrap();
}

mod gate;
