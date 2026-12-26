use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;
use crate::capability::parse_capability_requests;

const TIMEOUT: Duration = Duration::from_secs(30);
const OUTPUT_TRUNCATION: &str = "stdout: output truncated after 65536 bytes";

struct Outcome {
    result: Result<Value, PluginError>,
    logs: Vec<String>,
}

fn start_config() -> (WasmWorkerHandle, mpsc::Receiver<PluginHostEvent>, PathBuf) {
    let capabilities = [Capability::UiMessage, Capability::EditorExecute];
    let mut plugin = plugin_with("config.wasm");
    let mut execute = toml::Table::new();
    execute.insert(
        "commands".to_string(),
        toml::Value::Array(vec![toml::Value::String("mode.insert".to_string())]),
    );
    let mut requests = toml::Table::new();
    requests.insert("ui.message".to_string(), toml::Value::Boolean(true));
    requests.insert("editor.execute".to_string(), toml::Value::Table(execute));
    plugin.manifest.capability_requests = parse_capability_requests(&requests).0;
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let (handle, events) = start(plugin, grants(&name, &capabilities));
    (handle, events, dir)
}

fn invoke(
    handle: &WasmWorkerHandle,
    events: &mpsc::Receiver<PluginHostEvent>,
    request: u64,
    command: &str,
) -> Outcome {
    handle
        .invoke(
            request,
            command.to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let deadline = Instant::now() + TIMEOUT;
    let mut logs = Vec::new();
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            PluginHostEvent::Log { line, .. } => logs.push(line),
            PluginHostEvent::InvocationFinished { result, .. } => {
                return Outcome { result, logs };
            }
            _ => {}
        }
    }
}

fn text(outcome: Outcome) -> String {
    match outcome.result.unwrap() {
        Value::String(text) => text,
        value => panic!("expected text result, got {value}"),
    }
}

#[test]
fn clocks_are_available_without_a_grant() {
    let (handle, events, dir) = start_config();
    let output = text(invoke(&handle, &events, 1, "clock"));
    let fields: HashMap<&str, u64> = output
        .split_whitespace()
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key, value.parse().unwrap())
        })
        .collect();
    assert!(fields["mono_res"] > 0);
    assert!(fields["wall_secs"] > 0);
    assert!(fields["wall_ns"] < 1_000_000_000);
    assert!(fields["wall_res_secs"] > 0 || fields["wall_res_ns"] > 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn random_bytes_are_available_without_a_grant() {
    let (handle, events, dir) = start_config();
    let output = text(invoke(&handle, &events, 1, "random"));
    let parts = output.split_whitespace().collect::<Vec<_>>();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].len(), 16);
    assert_eq!(parts[1].len(), 32);
    assert!(parts[0].bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert!(parts[1].bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(parts[1], "0".repeat(32));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cli_arguments_and_environment_are_empty() {
    let (handle, events, dir) = start_config();
    assert_eq!(text(invoke(&handle, &events, 1, "cli")), "args=0 env=0");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stdin_is_closed_across_invocations() {
    let (handle, events, dir) = start_config();
    assert_eq!(text(invoke(&handle, &events, 1, "stdin")), "closed");
    assert_eq!(text(invoke(&handle, &events, 2, "stdin")), "closed");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stdout_and_stderr_are_drained_and_capped_per_call() {
    let (handle, events, dir) = start_config();
    for request in [1, 2] {
        let outcome = invoke(&handle, &events, request, "output");
        assert_eq!(outcome.result.unwrap(), json!("written"));
        assert!(
            outcome
                .logs
                .iter()
                .any(|line| line == "stderr: stderr-line"),
            "{:?}",
            outcome.logs
        );
        assert!(
            outcome.logs.iter().any(|line| line == OUTPUT_TRUNCATION),
            "missing output truncation log"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}
