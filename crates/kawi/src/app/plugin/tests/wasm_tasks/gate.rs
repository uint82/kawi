use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kawi_plugin::{
    Capability, RpcError, TaskInfo, TaskStartResult, TaskState, TaskStatusResult, TASK_NOT_FOUND,
};
use serde_json::{json, Value};

use super::{write_plugin, PLUGIN};
use crate::app::plugin::tests::common::{app, load_plugins, temp_dir, write_manifest};
use crate::app::App;

fn loaded_task_app(root: &Path, extra_plugins: &[&str]) -> App {
    write_plugin(root);
    for name in extra_plugins {
        write_manifest(root, name, "0.1.0", "");
    }
    let mut app = app();
    let loaded = kawi_task::load(&root.join("tasks.toml"));
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    app.set_tasks(loaded.tasks);
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app
}

fn revoke_task_run(app: &mut App) {
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&Capability::TaskRun);
    app.plugins.capabilities.replace(grants);
}

fn task_list(app: &mut App, plugin: &str) -> Vec<String> {
    let value = app
        .handle_plugin_request(plugin, "task.list", json!({}))
        .expect("task list");
    serde_json::from_value::<Vec<TaskInfo>>(value)
        .expect("task list result")
        .into_iter()
        .map(|task| task.name)
        .collect()
}

fn start_task(app: &mut App, name: &str) -> TaskStartResult {
    let value = app
        .handle_plugin_request(PLUGIN, "task.start", json!({ "name": name }))
        .expect("start task");
    serde_json::from_value(value).expect("start result")
}

fn task_status(app: &mut App, plugin: &str, job: u64) -> Result<TaskStatusResult, RpcError> {
    let value = app.handle_plugin_request(plugin, "task.status", json!({ "job": job }))?;
    Ok(serde_json::from_value(value).expect("task status result"))
}

fn cancel_task(app: &mut App, job: u64) {
    app.handle_plugin_request(PLUGIN, "task.cancel", json!({ "job": job }))
        .expect("cancel task");
}

fn wait_for_terminal_state(app: &mut App, job: u64) -> TaskStatusResult {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let status = task_status(app, PLUGIN, job).expect("task status");
        if status.state != TaskState::Running {
            return status;
        }
        assert!(Instant::now() < deadline, "task did not finish: {status:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn assert_denied_task_run(app: &App, before: &[String], redraw: bool) {
    assert!(!redraw);
    let mut expected = before.to_vec();
    expected.extend([
        "denied task.run".to_string(),
        "task.run is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

#[test]
fn denied_task_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("wasm-task-list-gate");
    let mut app = loaded_task_app(&root, &[]);
    let grants = app.plugins.capabilities.snapshot();
    revoke_task_run(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, "task.list", json!({}));

    assert_denied_task_run(&app, &before, redraw);
    app.plugins.capabilities.replace(grants);
    assert_eq!(
        task_list(&mut app, PLUGIN),
        ["fail", "many", "pass", "sleep"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn task_list_is_empty_for_another_plugin() {
    let root = temp_dir("wasm-task-list-owner");
    let mut app = loaded_task_app(&root, &["other"]);

    assert!(task_list(&mut app, "other").is_empty());
    assert_eq!(
        task_list(&mut app, PLUGIN),
        ["fail", "many", "pass", "sleep"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_task_start_through_the_host_gate_spawns_no_task() {
    let root = temp_dir("wasm-task-start-gate");
    let mut app = loaded_task_app(&root, &[]);
    let grants = app.plugins.capabilities.snapshot();
    revoke_task_run(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "task.start",
        json!({ "name": "pass" }),
    );

    assert_denied_task_run(&app, &before, redraw);
    let error = task_status(&mut app, PLUGIN, 0).expect_err("denied start must allocate no job");
    assert_eq!(error.code, TASK_NOT_FOUND);
    app.plugins.capabilities.replace(grants);
    let started = start_task(&mut app, "pass");
    assert_eq!(started.job, 0);
    let status = wait_for_terminal_state(&mut app, started.job);
    assert_eq!(status.state, TaskState::Exited);
    assert!(status.success);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_task_status_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("wasm-task-status-gate");
    let mut app = loaded_task_app(&root, &[]);
    let started = start_task(&mut app, "sleep");
    let grants = app.plugins.capabilities.snapshot();
    revoke_task_run(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "task.status",
        json!({ "job": started.job }),
    );

    assert_denied_task_run(&app, &before, redraw);
    app.plugins.capabilities.replace(grants);
    let status = task_status(&mut app, PLUGIN, started.job).expect("status after regrant");
    assert_eq!(status.state, TaskState::Running);
    cancel_task(&mut app, started.job);
    assert_eq!(
        wait_for_terminal_state(&mut app, started.job).state,
        TaskState::Cancelled
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_read_task_status() {
    let root = temp_dir("wasm-task-status-owner");
    let mut app = loaded_task_app(&root, &["other"]);
    let started = start_task(&mut app, "sleep");

    let error = task_status(&mut app, "other", started.job).expect_err("wrong plugin");

    assert_eq!(error.code, TASK_NOT_FOUND);
    assert_eq!(
        task_status(&mut app, PLUGIN, started.job)
            .expect("owner status")
            .state,
        TaskState::Running
    );
    cancel_task(&mut app, started.job);
    assert_eq!(
        wait_for_terminal_state(&mut app, started.job).state,
        TaskState::Cancelled
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_task_cancel_through_the_host_gate_leaves_the_task_running() {
    let root = temp_dir("wasm-task-cancel-gate");
    let mut app = loaded_task_app(&root, &[]);
    let started = start_task(&mut app, "sleep");
    let grants = app.plugins.capabilities.snapshot();
    revoke_task_run(&mut app);
    let before = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "task.cancel",
        json!({ "job": started.job }),
    );

    assert_denied_task_run(&app, &before, redraw);
    app.plugins.capabilities.replace(grants);
    assert_eq!(
        task_status(&mut app, PLUGIN, started.job)
            .expect("status after denial")
            .state,
        TaskState::Running
    );
    app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "task.cancel",
        json!({ "job": started.job }),
    );
    assert_eq!(
        wait_for_terminal_state(&mut app, started.job).state,
        TaskState::Cancelled
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_cancel_a_running_task() {
    let root = temp_dir("wasm-task-cancel-owner");
    let mut app = loaded_task_app(&root, &["other"]);
    let started = start_task(&mut app, "sleep");

    let error = app
        .handle_plugin_request("other", "task.cancel", json!({ "job": started.job }))
        .expect_err("wrong plugin");

    assert_eq!(error.code, TASK_NOT_FOUND);
    assert_eq!(
        task_status(&mut app, PLUGIN, started.job)
            .expect("owner status")
            .state,
        TaskState::Running
    );
    cancel_task(&mut app, started.job);
    assert_eq!(
        wait_for_terminal_state(&mut app, started.job).state,
        TaskState::Cancelled
    );
    fs::remove_dir_all(root).unwrap();
}
