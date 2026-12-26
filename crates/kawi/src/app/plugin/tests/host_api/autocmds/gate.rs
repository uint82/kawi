use std::fs;

use kawi_plugin::INVALID_PARAMS;
use serde_json::{json, Value};

use super::{assert_denied, gated_app, grant_autocmds, register_user, revoke_autocmds, PLUGIN};
use crate::app::plugin::tests::common::temp_dir;

#[test]
fn denied_autocmd_register_through_the_host_gate_adds_no_autocmd() {
    let root = temp_dir("autocmd-register-gate");
    let mut app = gated_app(&root);

    assert_denied(&mut app, "autocmd.register", json!({ "event": "user" }));

    assert!(app.plugins.registered_autocmds(PLUGIN).is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_autocmd_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("autocmd-list-gate");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    let registered = register_user(&mut app, PLUGIN, None);
    revoke_autocmds(&mut app, PLUGIN);

    assert_denied(&mut app, "autocmd.list", Value::Null);

    assert_eq!(app.plugins.registered_autocmds(PLUGIN), vec![registered]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_autocmd_remove_through_the_host_gate_keeps_the_registration() {
    let root = temp_dir("autocmd-remove-gate");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    let registered = register_user(&mut app, PLUGIN, None);
    let id = registered.id;
    revoke_autocmds(&mut app, PLUGIN);

    assert_denied(&mut app, "autocmd.remove", json!({ "id": id }));

    assert_eq!(app.plugins.registered_autocmds(PLUGIN), vec![registered]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_autocmd_clear_through_the_host_gate_keeps_registrations() {
    let root = temp_dir("autocmd-clear-gate");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    let registered = register_user(&mut app, PLUGIN, None);
    revoke_autocmds(&mut app, PLUGIN);

    assert_denied(&mut app, "autocmd.clear", Value::Null);

    assert_eq!(app.plugins.registered_autocmds(PLUGIN), vec![registered]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_emit_user_event_through_the_host_gate_emits_nothing() {
    let root = temp_dir("autocmd-emit-gate");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    let registered = register_user(&mut app, PLUGIN, Some("custom"));
    app.plugins.test_events.clear();
    revoke_autocmds(&mut app, PLUGIN);

    assert_denied(
        &mut app,
        "editor.emit_user_event",
        json!({ "name": "custom", "payload": "data" }),
    );

    assert!(app.plugins.test_events.is_empty());
    assert_eq!(app.plugins.registered_autocmds(PLUGIN), vec![registered]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejected_user_events_emit_nothing() {
    let root = temp_dir("autocmd-emit-invalid");
    let mut app = gated_app(&root);
    grant_autocmds(&mut app, PLUGIN);
    app.plugins.test_events.clear();

    for params in [
        json!({ "name": "" }),
        json!({ "name": "custom", "payload": "x".repeat(4_097) }),
    ] {
        let error = app
            .handle_plugin_request(PLUGIN, "editor.emit_user_event", params)
            .expect_err("invalid");
        assert_eq!(error.code, INVALID_PARAMS);
    }

    assert!(app.plugins.test_events.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn emit_user_event_succeeds_after_a_denied_attempt() {
    let root = temp_dir("autocmd-emit-recovery");
    let mut app = gated_app(&root);
    app.plugins.test_events.clear();
    assert_denied(
        &mut app,
        "editor.emit_user_event",
        json!({ "name": "custom", "payload": "data" }),
    );
    grant_autocmds(&mut app, PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "editor.emit_user_event",
        json!({ "name": "custom", "payload": "data" }),
    );

    assert!(!redraw);
    assert_eq!(
        app.plugins.test_events,
        vec![(
            "user".to_string(),
            json!({ "name": "custom", "payload": "data" })
        )]
    );
    fs::remove_dir_all(root).unwrap();
}
