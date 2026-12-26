use std::fs;
use std::time::{Duration, Instant};

use kawi_plugin::{Capability, Scope, TimerAfterParams, VariableScope, VariableTarget};
use serde_json::json;

use super::common::{
    app, start_plugin_command, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT,
};
use super::manager::install;

#[test]
fn disabling_a_managed_plugin_clears_its_runtime_resources() {
    let root = temp_dir("manager-disable-cleanup");
    let mut app = app();
    install(&mut app, &root);
    start_plugin_command(&mut app, "echo.ping", None);
    wait_until_ready(&mut app, "echo");
    app.handle_plugin_request(
        "echo",
        "ui.panel_open",
        json!({"title": "Echo", "height": 4, "lines": []}),
    )
    .expect("open panel");
    app.handle_plugin_request(
        "echo",
        "ui.progress_start",
        json!({"title": "Echo", "message": "working", "fraction": 0.5}),
    )
    .expect("start progress");
    app.handle_plugin_request(
        "echo",
        "variable.set",
        json!({"target": {"scope": "plugin"}, "key": "state", "value": 1}),
    )
    .expect("set variable");
    app.plugins
        .register_after_timer(
            "echo",
            TimerAfterParams {
                delay_ms: 0,
                payload: None,
            },
            Instant::now(),
        )
        .expect("register timer");
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut("echo")
        .expect("echo grants")
        .granted
        .insert(Capability::EditorAutocmds, Scope::Unscoped);
    app.plugins.capabilities.replace(grants);
    app.handle_plugin_request("echo", "autocmd.register", json!({"event": "user"}))
        .expect("register autocmd");
    app.handle_plugin_request(
        "echo",
        "command.register",
        json!({"id": "extra", "title": "Extra"}),
    )
    .expect("register command");

    app.handle_plugin_command("disable echo");
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while !app.plugin_panel_views().is_empty() {
        assert!(Instant::now() < deadline, "cleanup did not run");
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }

    let target = VariableTarget {
        scope: VariableScope::Plugin,
        buffer: None,
        window: None,
    };
    assert!(!app.plugins.contains("echo"));
    assert!(app.plugin_panel_views().is_empty());
    assert!(app.plugin_ui.progress_text().is_none());
    assert!(app.plugins.registered_timers("echo").is_empty());
    assert!(app.plugins.registered_autocmds("echo").is_empty());
    assert!(app.plugins.get_variable("echo", target, "state").is_none());
    assert!(app.commands.find("echo.extra").is_none());
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}
