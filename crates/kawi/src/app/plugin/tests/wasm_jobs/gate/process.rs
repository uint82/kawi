use std::fs;
use std::time::{Duration, Instant};

use kawi_plugin::{JobState, ProcessJobEvent, JOB_NOT_FOUND};
use serde_json::{json, Value};

use super::{
    assert_denied_process_spawn, job_state, kill_job, loaded_process_app, open_cat_job,
    revoke_process_spawn, PLUGIN,
};
use crate::app::plugin::tests::common::temp_dir;
use crate::app::App;

fn close_stdin(app: &mut App, job: u64) {
    app.handle_plugin_request(PLUGIN, "process.close_stdin", json!({ "job": job }))
        .expect("close stdin");
}

fn wait_for_output(app: &mut App, job: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut output = String::new();
    loop {
        let value = app
            .handle_plugin_request(PLUGIN, "process.poll", json!({ "job": job }))
            .expect("poll");
        let events: Vec<ProcessJobEvent> = serde_json::from_value(value).expect("job events");
        for event in events {
            match event {
                ProcessJobEvent::Output(event) => output.push_str(&event.data),
                ProcessJobEvent::Exited(_) => return output,
            }
        }
        assert!(Instant::now() < deadline, "job did not exit: {output}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn denied_process_signal_through_the_host_gate_leaves_the_job_running() {
    let root = temp_dir("wasm-process-signal-gate");
    let mut app = loaded_process_app(&root, &[]);
    let open = open_cat_job(&mut app);
    revoke_process_spawn(&mut app);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.signal",
        json!({ "job": open.job, "signal": "kill" }),
    );

    assert_denied_process_spawn(&app, redraw);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_signal_a_running_job() {
    let root = temp_dir("wasm-process-signal-owner");
    let mut app = loaded_process_app(&root, &["other"]);
    let open = open_cat_job(&mut app);

    let error = app
        .handle_plugin_request(
            "other",
            "process.signal",
            json!({ "job": open.job, "signal": "kill" }),
        )
        .expect_err("wrong plugin");

    assert_eq!(error.code, JOB_NOT_FOUND);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_process_status_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("wasm-process-status-gate");
    let mut app = loaded_process_app(&root, &[]);
    let open = open_cat_job(&mut app);
    revoke_process_spawn(&mut app);
    let mut expected_logs = app.plugins.logs(PLUGIN);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.status",
        json!({ "job": open.job }),
    );

    assert!(!redraw);
    expected_logs.extend([
        "denied process.spawn".to_string(),
        "process.spawn is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected_logs);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_read_job_status() {
    let root = temp_dir("wasm-process-status-owner");
    let mut app = loaded_process_app(&root, &["other"]);
    let open = open_cat_job(&mut app);

    let error = app
        .handle_plugin_request("other", "process.status", json!({ "job": open.job }))
        .expect_err("wrong plugin");

    assert_eq!(error.code, JOB_NOT_FOUND);
    assert_eq!(job_state(&mut app, open.job), JobState::Running);
    kill_job(&mut app, open.job);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_process_write_through_the_host_gate_sends_no_data() {
    let root = temp_dir("wasm-process-write-gate");
    let mut app = loaded_process_app(&root, &[]);
    let open = open_cat_job(&mut app);
    let grants = app.plugins.capabilities.snapshot();
    revoke_process_spawn(&mut app);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.write",
        json!({ "job": open.job, "data": "denied\n" }),
    );

    assert_denied_process_spawn(&app, redraw);
    app.plugins.capabilities.replace(grants);
    app.handle_plugin_request(
        PLUGIN,
        "process.write",
        json!({ "job": open.job, "data": "allowed\n" }),
    )
    .expect("write after denial");
    close_stdin(&mut app, open.job);
    assert_eq!(wait_for_output(&mut app, open.job), "allowed\n");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_write_to_a_running_job() {
    let root = temp_dir("wasm-process-write-owner");
    let mut app = loaded_process_app(&root, &["other"]);
    let open = open_cat_job(&mut app);

    let error = app
        .handle_plugin_request(
            "other",
            "process.write",
            json!({ "job": open.job, "data": "denied\n" }),
        )
        .expect_err("wrong plugin");

    assert_eq!(error.code, JOB_NOT_FOUND);
    app.handle_plugin_request(
        PLUGIN,
        "process.write",
        json!({ "job": open.job, "data": "allowed\n" }),
    )
    .expect("owner write");
    close_stdin(&mut app, open.job);
    assert_eq!(wait_for_output(&mut app, open.job), "allowed\n");
    fs::remove_dir_all(root).unwrap();
}
