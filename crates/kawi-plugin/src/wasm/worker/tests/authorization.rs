use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;

const TIMEOUT: Duration = Duration::from_secs(30);

struct Fixture {
    handle: WasmWorkerHandle,
    events: mpsc::Receiver<PluginHostEvent>,
    capabilities: CapabilityRegistry,
    name: String,
    dir: PathBuf,
}

fn start_autocmds() -> Fixture {
    let plugin = request(
        plugin_with("autocmds.wasm"),
        &[
            Capability::EditorAutocmds,
            Capability::EditorSchedule,
            Capability::UiMessage,
        ],
    );
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let capabilities = grants(
        &name,
        &[
            Capability::EditorAutocmds,
            Capability::EditorSchedule,
            Capability::UiMessage,
        ],
    );
    let registry = capabilities.clone();
    let (handle, events) = start(plugin, capabilities);
    Fixture {
        handle,
        events,
        capabilities: registry,
        name,
        dir,
    }
}

fn block_on_count(fixture: &Fixture, request: u64) -> Value {
    fixture
        .handle
        .invoke(
            request,
            "count".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let (id, message) = next_message(&fixture.events);
    assert_eq!(message, json!("0"));
    id
}

#[test]
fn revoking_editor_autocmds_drops_a_queued_callback() {
    let fixture = start_autocmds();
    let blocked = block_on_count(&fixture, 1);
    assert_eq!(
        fixture
            .handle
            .callback(7, "user", json!({"name": "custom", "payload": "stale"}))
            .unwrap(),
        NotifyOutcome::Queued
    );
    revoke(
        &fixture.capabilities,
        &fixture.name,
        Capability::EditorAutocmds,
    );
    fixture
        .handle
        .invoke(
            2,
            "last".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    fixture.handle.respond(blocked, Ok(json!(null))).unwrap();
    assert_eq!(next_invocation(&fixture.events).unwrap(), json!("0"));
    let (id, message) = next_message(&fixture.events);
    assert_eq!(message, json!(""));
    fixture.handle.respond(id, Ok(json!(null))).unwrap();
    assert_eq!(next_invocation(&fixture.events).unwrap(), json!(""));
    let _ = std::fs::remove_dir_all(fixture.dir);
}

#[test]
fn revoking_editor_schedule_drops_a_queued_timer_callback() {
    let fixture = start_autocmds();
    let blocked = block_on_count(&fixture, 1);
    assert_eq!(
        fixture
            .handle
            .timer_callback(9, Some("stale".to_string()))
            .unwrap(),
        NotifyOutcome::Queued
    );
    revoke(
        &fixture.capabilities,
        &fixture.name,
        Capability::EditorSchedule,
    );
    fixture
        .handle
        .invoke(
            2,
            "count".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    fixture.handle.respond(blocked, Ok(json!(null))).unwrap();
    assert_eq!(next_invocation(&fixture.events).unwrap(), json!("0"));
    let (id, message) = next_message(&fixture.events);
    assert_eq!(message, json!("0"));
    fixture.handle.respond(id, Ok(json!(null))).unwrap();
    assert_eq!(next_invocation(&fixture.events).unwrap(), json!("0"));
    let _ = std::fs::remove_dir_all(fixture.dir);
}

fn revoke(registry: &CapabilityRegistry, plugin: &str, capability: Capability) {
    let mut effective = registry.get(plugin);
    effective.granted.remove(&capability);
    registry.replace(BTreeMap::from([(plugin.to_string(), effective)]));
}

#[test]
fn shutdown_drops_queued_callbacks_and_fails_invocations() {
    let fixture = start_autocmds();
    block_on_count(&fixture, 1);
    fixture
        .handle
        .callback(7, "user", json!({"name": "custom", "payload": "stale"}))
        .unwrap();
    fixture
        .handle
        .timer_callback(9, Some("stale".to_string()))
        .unwrap();
    fixture
        .handle
        .invoke(
            2,
            "last".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    fixture.handle.shutdown();
    let first = next_result_for(&fixture.events, 1).unwrap_err();
    assert_eq!(first, PluginError::Shutdown);
    assert_eq!(
        next_result_for(&fixture.events, 2).unwrap_err(),
        PluginError::Shutdown
    );
    let _ = std::fs::remove_dir_all(fixture.dir);
}

#[test]
fn restart_drops_queued_callbacks_and_fails_invocations() {
    let fixture = start_autocmds();
    block_on_count(&fixture, 1);
    fixture
        .handle
        .callback(7, "user", json!({"name": "custom", "payload": "stale"}))
        .unwrap();
    fixture
        .handle
        .timer_callback(9, Some("stale".to_string()))
        .unwrap();
    fixture
        .handle
        .invoke(
            2,
            "last".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    fixture.handle.restart().unwrap();
    let first = next_result_for(&fixture.events, 1).unwrap_err();
    assert_eq!(first, PluginError::Restart);
    assert_eq!(
        next_result_for(&fixture.events, 2).unwrap_err(),
        PluginError::Restart
    );
    wait_for_ready(&fixture.handle);
    let _ = std::fs::remove_dir_all(fixture.dir);
}

fn next_result_for(
    events: &mpsc::Receiver<PluginHostEvent>,
    request: u64,
) -> Result<Value, PluginError> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            PluginHostEvent::InvocationFinished {
                request: finished,
                result,
                ..
            } if finished == request => return result,
            PluginHostEvent::HostRequest { method, .. } => {
                panic!("unexpected host request: {method}")
            }
            PluginHostEvent::Log { .. } | PluginHostEvent::StatusChanged { .. } => {}
            _ => {}
        }
    }
}

fn wait_for_ready(handle: &WasmWorkerHandle) {
    let deadline = Instant::now() + TIMEOUT;
    while !matches!(handle.status(), PluginStatus::Ready) {
        assert!(
            Instant::now() < deadline,
            "worker did not become ready: {:?}",
            handle.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn next_message(events: &mpsc::Receiver<PluginHostEvent>) -> (Value, Value) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            PluginHostEvent::HostRequest {
                id, method, params, ..
            } if method == "ui.message" => return (id, params["message"].clone()),
            PluginHostEvent::Log { line, .. } => panic!("plugin log: {line}"),
            _ => {}
        }
    }
}

fn next_invocation(events: &mpsc::Receiver<PluginHostEvent>) -> Result<Value, PluginError> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let PluginHostEvent::InvocationFinished { result, .. } = event {
            return result;
        }
    }
}
