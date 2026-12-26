use std::fs;
use std::path::Path;

use kawi_plugin::{Capability, JobState, ProcessOpenResult, ProcessStatusResult, JOB_NOT_FOUND};
use serde_json::{json, Value};

use crate::app::plugin::tests::common::{app, load_plugins, temp_dir, write_manifest};
use crate::app::App;

use super::{write_plugin, PLUGIN};

mod process;

fn loaded_process_app(root: &Path, extra_plugins: &[&str]) -> App {
    write_plugin(root);
    for name in extra_plugins {
        write_manifest(root, name, "0.1.0", "");
    }
    let mut app = app();
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app
}

fn open_cat_job(app: &mut App) -> ProcessOpenResult {
    let value = app
        .handle_plugin_request(
            PLUGIN,
            "process.open",
            json!({ "command": "/bin/cat", "stdin": "pipe" }),
        )
        .expect("open");
    serde_json::from_value(value).expect("open result")
}

fn revoke_process_spawn(app: &mut App) {
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&Capability::ProcessSpawn);
    app.plugins.capabilities.replace(grants);
}

fn job_state(app: &mut App, job: u64) -> JobState {
    let value = app
        .handle_plugin_request(PLUGIN, "process.status", json!({ "job": job }))
        .expect("status");
    let status: ProcessStatusResult = serde_json::from_value(value).expect("status result");
    status.state
}

fn kill_job(app: &mut App, job: u64) {
    app.handle_plugin_request(PLUGIN, "process.kill", json!({ "job": job }))
        .expect("cleanup kill");
}

fn assert_denied_process_spawn(app: &App, redraw: bool) {
    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied process.spawn"));
}

#[test]
fn denied_process_close_stdin_through_the_host_gate_keeps_stdin_open() {
    let root = temp_dir("wasm-process-close-stdin-gate");
    let mut app = loaded_process_app(&root, &[]);
    let open = open_cat_job(&mut app);
    revoke_process_spawn(&mut app);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.close_stdin",
        json!({ "job": open.job }),
    );

    assert_denied_process_spawn(&app, redraw);
    app.handle_plugin_request(
        PLUGIN,
        "process.write",
        json!({ "job": open.job, "data": "still open\n" }),
    )
    .expect("denied close must leave stdin open");
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_process_kill_through_the_host_gate_leaves_the_job_running() {
    let root = temp_dir("wasm-process-kill-gate");
    let mut app = loaded_process_app(&root, &[]);
    let open = open_cat_job(&mut app);
    revoke_process_spawn(&mut app);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.kill",
        json!({ "job": open.job }),
    );

    assert_denied_process_spawn(&app, redraw);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_kill_a_running_job() {
    let root = temp_dir("wasm-process-kill-owner");
    let mut app = loaded_process_app(&root, &["other"]);
    let open = open_cat_job(&mut app);

    let error = app
        .handle_plugin_request("other", "process.kill", json!({ "job": open.job }))
        .expect_err("wrong plugin");

    assert_eq!(error.code, JOB_NOT_FOUND);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_process_open_through_the_host_gate_spawns_no_job() {
    let root = temp_dir("wasm-process-open-gate");
    let mut app = loaded_process_app(&root, &[]);
    let grants = app.plugins.capabilities.snapshot();
    revoke_process_spawn(&mut app);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.open",
        json!({ "command": "/bin/cat", "stdin": "pipe" }),
    );

    assert_denied_process_spawn(&app, redraw);
    app.plugins.capabilities.replace(grants);
    let open = open_cat_job(&mut app);
    assert_eq!(open.job, 1);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}
