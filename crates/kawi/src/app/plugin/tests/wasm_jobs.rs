use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::common::*;
use crate::app::App;

const PLUGIN: &str = "wasm-jobs";

mod gate;

fn write_plugin(root: &Path) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kawi-plugin/tests/fixtures/wasm/job-plugin.wasm");
    let bytes = fs::read(fixture).expect("job fixture");
    let dir = root.join(PLUGIN);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), &bytes).unwrap();
    fs::write(
        dir.join("plugin.toml"),
        format!(
            r#"name = "{PLUGIN}"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "sha256:{:x}"
timeout_ms = 5000

[capabilities]
"ui.message" = true
"process.spawn" = {{ commands = ["/bin/sh", "/bin/cat", "/bin/sleep"] }}

[[commands]]
id = "start"
title = "Start a job"

[[commands]]
id = "echo"
title = "Start an echo job"

[[commands]]
id = "signal"
title = "Signal a job"

[[commands]]
id = "kill"
title = "Kill a job"

[[commands]]
id = "drain"
title = "Drain job events"

[[commands]]
id = "drop"
title = "Drop a job stream"

[[commands]]
id = "count"
title = "Count job events"

[[commands]]
id = "wait"
title = "Wait for job exit"

[[commands]]
id = "background"
title = "Start a background job"

[[commands]]
id = "background-kill"
title = "Start and kill a background job"
"#,
            Sha256::digest(&bytes)
        ),
    )
    .unwrap();
}

fn wait_for_drain(app: &mut App, job: &str) -> String {
    std::thread::sleep(Duration::from_millis(1100));
    invoke_plugin_args(
        app,
        &format!("{PLUGIN}.drain"),
        Some(toml::Value::String(job.to_string())),
    )
    .unwrap_or_else(|| panic!("drain result: {:?}", app.plugins.logs(PLUGIN)))
}

#[test]
fn wasm_plugin_opens_and_drains_a_job() {
    let root = temp_dir("wasm-job");
    write_plugin(&root);
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.start"), None).expect("job id");
    let result = wait_for_drain(&mut app, &job);
    assert!(result.contains("out:hello;"), "{result}");
    assert!(result.contains("err:err;"), "{result}");
    assert!(
        result.contains("exit:JobState::Exited:Some(7):None;"),
        "{result}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_writes_and_closes_stdin() {
    let root = temp_dir("wasm-job-echo");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.echo"), None).expect("job id");
    let result = wait_for_drain(&mut app, &job);
    assert!(result.contains("out:hello ;"), "{result}");
    assert!(
        result.contains("exit:JobState::Exited:Some(0):None;"),
        "{result}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_signals_a_job() {
    let root = temp_dir("wasm-job-signal");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.signal"), None).expect("job id");
    let result = wait_for_drain(&mut app, &job);
    assert!(
        result.contains("exit:JobState::Exited:None:Some(15);"),
        "{result}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_kills_a_job() {
    let root = temp_dir("wasm-job-kill");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.kill"), None).expect("job id");
    let result = wait_for_drain(&mut app, &job);
    assert!(result.contains("exit:JobState::Killed:None:"), "{result}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dropping_a_job_stream_cancels_and_resolves_the_future() {
    let root = temp_dir("wasm-job-drop");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let result = invoke_plugin(&mut app, &format!("{PLUGIN}.drop")).expect("drop result");
    assert!(result.starts_with("drop:JobState::Killed:"), "{result}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_reads_every_job_event_without_drops() {
    let root = temp_dir("wasm-job-count");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let result = invoke_plugin(&mut app, &format!("{PLUGIN}.count"))
        .unwrap_or_else(|| panic!("count result: {:?}", app.plugins.logs(PLUGIN)));
    assert_eq!(result, "count:1500:JobState::Exited;");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn restarting_a_plugin_resolves_an_open_job_terminal_future() {
    let root = temp_dir("wasm-job-restart");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    start_plugin_command(&mut app, &format!("{PLUGIN}.wait"), None);
    wait_for_message(&mut app, "opened");
    for _ in 0..10 {
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    app.plugins.restart(Some(PLUGIN)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.plugins.in_flight.contains(PLUGIN) {
        assert!(
            Instant::now() < deadline,
            "restart did not resolve the open job: {:?}",
            app.plugins.logs(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(1100));
    let result = invoke_plugin(&mut app, &format!("{PLUGIN}.drop"))
        .unwrap_or_else(|| panic!("drop after restart: {:?}", app.plugins.logs(PLUGIN)));
    assert!(result.starts_with("drop:JobState::Killed:"), "{result}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_a_plugin_resolves_an_open_job_terminal_future() {
    let root = temp_dir("wasm-job-stop");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    start_plugin_command(&mut app, &format!("{PLUGIN}.wait"), None);
    wait_for_message(&mut app, "opened");
    for _ in 0..10 {
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    app.plugins.stop_plugin(PLUGIN);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app
        .message
        .as_deref()
        .is_some_and(|message| message.contains("plugin"))
    {
        assert!(
            Instant::now() < deadline,
            "stop did not resolve the open job: {:?} {:?}",
            app.message,
            app.plugins.logs(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reloading_plugins_resolves_an_open_job_terminal_future() {
    let root = temp_dir("wasm-job-reload");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    start_plugin_command(&mut app, &format!("{PLUGIN}.wait"), None);
    wait_for_message(&mut app, "opened");
    for _ in 0..10 {
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    app.plugins
        .reload(&mut app.commands, &mut app.keymaps, &app.leaders, None)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app
        .message
        .as_deref()
        .is_some_and(|message| message.contains("plugin"))
    {
        assert!(
            Instant::now() < deadline,
            "reload did not resolve the open job: {:?} {:?}",
            app.message,
            app.plugins.logs(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_drains_a_background_job_through_callbacks() {
    let root = temp_dir("wasm-job-background");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.background"), None)
        .expect("background job id");
    std::thread::sleep(Duration::from_millis(1100));
    let result = wait_for_message_containing(&mut app, &format!("bg:{job}:"));
    assert!(result.contains("out:bg;"), "{result}");
    assert!(result.contains("err:err;"), "{result}");
    assert!(
        result.contains("exit:JobState::Exited:Some(4):None;"),
        "{result}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wasm_plugin_kills_a_background_job_from_its_callback() {
    let root = temp_dir("wasm-job-background-kill");
    write_plugin(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let job = invoke_plugin_args(&mut app, &format!("{PLUGIN}.background-kill"), None)
        .expect("background job id");
    std::thread::sleep(Duration::from_millis(1100));
    let result = wait_for_message_containing(&mut app, &format!("bg:{job}:"));
    assert!(result.contains("exit:JobState::Killed:"), "{result}");
    fs::remove_dir_all(root).unwrap();
}

fn wait_for_message_containing(app: &mut App, needle: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        app.poll_plugins();
        if let Some(message) = app.message.as_deref() {
            if message.contains(needle) {
                return message.to_string();
            }
        }
        assert!(
            Instant::now() < deadline,
            "message containing {needle} did not arrive: {:?}",
            app.plugins.logs(PLUGIN)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_message(app: &mut App, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while app.message.as_deref() != Some(expected) {
        assert!(
            Instant::now() < deadline,
            "message {expected} did not arrive: {:?}",
            app.plugins.logs(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
}
