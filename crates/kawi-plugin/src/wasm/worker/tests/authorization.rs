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
    start_autocmds_with(&[])
}

fn start_autocmds_with(extra: &[Capability]) -> Fixture {
    let mut requested = vec![
        Capability::EditorAutocmds,
        Capability::EditorSchedule,
        Capability::EditorVariables,
        Capability::UiMessage,
    ];
    requested.extend_from_slice(extra);
    let plugin = request(plugin_with("autocmds.wasm"), &requested);
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let capabilities = grants(&name, &requested);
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

mod callbacks;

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
