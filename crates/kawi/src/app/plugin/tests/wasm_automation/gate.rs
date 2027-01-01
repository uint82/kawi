use std::fs;
use std::path::Path;

use kawi_plugin::{Capability, TimerInfo};
use serde_json::{json, Value};

use super::{loaded_app, write_plugin};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

const PLUGIN: &str = "wasm";

fn timer_app(root: &Path, extra_plugins: &[&str]) -> App {
    write_plugin(root);
    for name in extra_plugins {
        write_manifest(
            root,
            name,
            "0.1.0",
            "[capabilities]\n\"editor.schedule\" = true\n",
        );
    }
    loaded_app(root)
}

fn revoke_schedule(app: &mut App) {
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&Capability::EditorSchedule);
    app.plugins.capabilities.replace(grants);
}

fn register_timer(app: &mut App, plugin: &str, method: &str, params: Value) -> u64 {
    app.handle_plugin_request(plugin, method, params)
        .expect("register timer")
        .as_u64()
        .expect("timer id")
}

fn timer_ids(app: &App, plugin: &str) -> Vec<u64> {
    app.plugins
        .registered_timers(plugin)
        .into_iter()
        .map(|timer| timer.id)
        .collect()
}

fn assert_denied_schedule(app: &App, before: &[String], redraw: bool) {
    assert!(!redraw);
    let mut expected = before.to_vec();
    expected.extend([
        "denied editor.schedule".to_string(),
        "editor.schedule is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

#[test]
fn denied_timer_after_through_the_host_gate_registers_no_timer() {
    let root = temp_dir("timer-after-gate");
    let mut app = timer_app(&root, &[]);
    let grants = app.plugins.capabilities.snapshot();
    revoke_schedule(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "timer.after",
        json!({ "delay_ms": 0 }),
    );

    assert_denied_schedule(&app, &before, redraw);
    assert!(timer_ids(&app, PLUGIN).is_empty());
    app.plugins.capabilities.replace(grants);
    let id = register_timer(&mut app, PLUGIN, "timer.after", json!({ "delay_ms": 0 }));
    assert_eq!(id, 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_timer_every_through_the_host_gate_registers_no_timer() {
    let root = temp_dir("timer-every-gate");
    let mut app = timer_app(&root, &[]);
    let grants = app.plugins.capabilities.snapshot();
    revoke_schedule(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "timer.every",
        json!({ "interval_ms": 10 }),
    );

    assert_denied_schedule(&app, &before, redraw);
    assert!(timer_ids(&app, PLUGIN).is_empty());
    app.plugins.capabilities.replace(grants);
    let id = register_timer(
        &mut app,
        PLUGIN,
        "timer.every",
        json!({ "interval_ms": 10 }),
    );
    assert_eq!(id, 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_timer_cancel_through_the_host_gate_leaves_the_timer_registered() {
    let root = temp_dir("timer-cancel-gate");
    let mut app = timer_app(&root, &[]);
    let id = register_timer(
        &mut app,
        PLUGIN,
        "timer.after",
        json!({ "delay_ms": 60_000 }),
    );
    let grants = app.plugins.capabilities.snapshot();
    revoke_schedule(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw =
        app.handle_plugin_host_request(PLUGIN, Value::Null, "timer.cancel", json!({ "timer": id }));

    assert_denied_schedule(&app, &before, redraw);
    assert_eq!(timer_ids(&app, PLUGIN), vec![id]);
    app.plugins.capabilities.replace(grants);
    let value = app
        .handle_plugin_request(PLUGIN, "timer.cancel", json!({ "timer": id }))
        .expect("cancel after regrant");
    assert_eq!(value, Value::Bool(true));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_timer_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("timer-list-gate");
    let mut app = timer_app(&root, &[]);
    let id = register_timer(
        &mut app,
        PLUGIN,
        "timer.after",
        json!({ "delay_ms": 60_000, "payload": "private" }),
    );
    revoke_schedule(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, "timer.list", Value::Null);

    assert_denied_schedule(&app, &before, redraw);
    assert_eq!(timer_ids(&app, PLUGIN), vec![id]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_cancel_a_timer() {
    let root = temp_dir("timer-cancel-owner");
    let mut app = timer_app(&root, &["other"]);
    let id = register_timer(
        &mut app,
        PLUGIN,
        "timer.after",
        json!({ "delay_ms": 60_000 }),
    );

    let cancelled = app
        .handle_plugin_request("other", "timer.cancel", json!({ "timer": id }))
        .expect("foreign cancel");

    assert_eq!(cancelled, Value::Bool(false));
    assert_eq!(timer_ids(&app, PLUGIN), vec![id]);
    let cancelled = app
        .handle_plugin_request(PLUGIN, "timer.cancel", json!({ "timer": id }))
        .expect("owner cancel");
    assert_eq!(cancelled, Value::Bool(true));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_lists_only_its_own_timers() {
    let root = temp_dir("timer-list-owner");
    let mut app = timer_app(&root, &["other"]);
    let owner = register_timer(
        &mut app,
        PLUGIN,
        "timer.after",
        json!({ "delay_ms": 60_000 }),
    );
    let other = register_timer(
        &mut app,
        "other",
        "timer.after",
        json!({ "delay_ms": 60_000 }),
    );

    let value = app
        .handle_plugin_request("other", "timer.list", Value::Null)
        .expect("other timers");
    let listed: Vec<TimerInfo> = serde_json::from_value(value).expect("other timer list");

    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, other);
    assert_ne!(owner, other);
    fs::remove_dir_all(root).unwrap();
}
