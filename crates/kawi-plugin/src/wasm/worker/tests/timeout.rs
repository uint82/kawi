use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::wasm::WasmRuntime;

#[test]
fn starts_fresh_after_a_blocked_host_call_times_out() {
    let plugin = request(plugin_with("editor-host.wasm"), &[Capability::EditorRead]);
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let capabilities = grants(&name, &[Capability::EditorRead]);
    let (handle, events_rx) = start(plugin, capabilities);
    handle
        .invoke(
            1,
            "read".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    wait_for_host_request(&events_rx, "editor.get_state");
    let started = Instant::now();
    let error = wait_for_invocation_error(&events_rx);
    assert_eq!(error, PluginError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(matches!(
        handle.status(),
        PluginStatus::Backoff { .. } | PluginStatus::Disabled
    ));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn recovers_after_a_timeout_and_backoff() {
    let plugin = request(plugin_with("editor-host.wasm"), &[Capability::EditorRead]);
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let capabilities = grants(&name, &[Capability::EditorRead]);
    let (handle, events_rx) = start(plugin, capabilities);
    handle
        .invoke(
            7,
            "read".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    wait_for_host_request(&events_rx, "editor.get_state");
    let error = wait_for_invocation_error(&events_rx);
    assert_eq!(error, PluginError::Timeout);
    assert!(matches!(handle.status(), PluginStatus::Backoff { .. }));

    std::thread::sleep(Duration::from_millis(350));
    handle
        .invoke(
            8,
            "read".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let id = wait_for_host_request(&events_rx, "editor.get_state");
    handle
        .respond(
            id,
            Ok(json!({
                "buffer": 42,
                "revision": 1,
                "path": null,
                "language": null,
                "mode": "normal",
                "cursor": { "line": 0, "byte_column": 0 },
                "selection": null,
                "text": null
            })),
        )
        .unwrap();
    let result = wait_for_invocation_success(&events_rx);
    assert_eq!(result, json!(42));
    assert_eq!(handle.status(), PluginStatus::Ready);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rejects_a_session_that_finishes_after_its_startup_deadline() {
    let mut plugin = plugin_with("echo.wasm");
    let dir = plugin.dir.clone();
    plugin.manifest.timeout_ms = 0;
    let (events, _events_rx) = mpsc::channel();
    let (wake, _wake_rx) = mpsc::channel();
    let result = Session::open(
        &plugin,
        &CapabilityRegistry::default(),
        &HostEnvironment::default(),
        SessionInit {
            events,
            wake,
            pending: pending_calls(),
            cancellation: Cancellation::new(),
            pool: kawi_process::ProcessPool::new(crate::protocol::MAX_CHILD_PROCESSES_PER_PLUGIN),
            operation_wakes: OperationWakes::default(),
            memory: crate::memory::PluginMemory::new(),
            wait: InvocationWait::default(),
        },
    );
    assert_eq!(result.err(), Some(PluginError::Timeout));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn restart_cancels_a_blocked_host_call() {
    let plugin = request(plugin_with("editor-host.wasm"), &[Capability::EditorRead]);
    let dir = plugin.dir.clone();
    let name = plugin.manifest.name.clone();
    let capabilities = grants(&name, &[Capability::EditorRead]);
    let (handle, events_rx) = start(plugin, capabilities);
    handle
        .invoke(
            2,
            "read".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    wait_for_host_request(&events_rx, "editor.get_state");
    let started = Instant::now();
    handle.restart().unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(error.to_string().contains("restart"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(wait_for_status(&handle, PluginStatus::Ready));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn restart_cancels_an_uncooperative_invocation() {
    let mut plugin = request(plugin_with("loop.wasm"), &[]);
    let dir = plugin.dir.clone();
    plugin.manifest.timeout_ms = 5_000;
    let name = plugin.manifest.name.clone();
    let (handle, events_rx) = start(plugin, grants(&name, &[]));
    handle.activate().unwrap();
    assert!(wait_for_status(&handle, PluginStatus::Ready));
    handle
        .invoke(
            10,
            "loop".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    handle.restart().unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert_eq!(error, PluginError::Restart);
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(wait_for_status(&handle, PluginStatus::Ready));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shutdown_cancels_an_uncooperative_invocation() {
    let mut plugin = plugin_with("loop.wasm");
    let dir = plugin.dir.clone();
    plugin.manifest.timeout_ms = 5_000;
    let name = plugin.manifest.name.clone();
    let (handle, events_rx) = start(plugin, grants(&name, &[]));
    handle.activate().unwrap();
    assert!(wait_for_status(&handle, PluginStatus::Ready));
    handle
        .invoke(
            11,
            "loop".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    handle.shutdown();
    let error = wait_for_invocation_error(&events_rx);
    assert_eq!(error, PluginError::Shutdown);
    assert!(started.elapsed() < Duration::from_secs(1));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reports_a_requested_import_without_a_grant() {
    let plugin = request(plugin_with("editor-host.wasm"), &[Capability::EditorRead]);
    let dir = plugin.dir.clone();
    let (handle, events_rx) = start(plugin, CapabilityRegistry::default());
    handle
        .invoke(
            3,
            "read".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(
        error
            .to_string()
            .contains("plugin requests editor.read, not granted"),
        "{error}"
    );
    assert!(matches!(
        handle.status(),
        PluginStatus::Backoff { .. } | PluginStatus::Disabled
    ));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rejects_component_bytes_that_changed_after_load() {
    let mut plugin = plugin_with("echo.wasm");
    let dir = plugin.dir.clone();
    let hash = WasmRuntime::new()
        .unwrap()
        .inspect(&fixture("echo.wasm"), None, &[])
        .unwrap()
        .hash;
    plugin.computed_hash = Some(hash);
    std::fs::write(dir.join("plugin.wasm"), b"changed").unwrap();
    let (handle, events_rx) = start(plugin, CapabilityRegistry::default());
    handle
        .invoke(
            4,
            "ping".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(error.to_string().contains("hash changed"), "{error}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rejects_oversized_components_during_session_start() {
    let plugin = plugin_with("echo.wasm");
    let dir = plugin.dir.clone();
    let file = std::fs::File::create(dir.join("plugin.wasm")).unwrap();
    file.set_len(crate::component_reader::MAX_COMPONENT_BYTES + 1)
        .unwrap();
    let (handle, events_rx) = start(plugin, CapabilityRegistry::default());
    handle
        .invoke(
            5,
            "ping".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(
        error
            .to_string()
            .contains("component exceeds the maximum size"),
        "{error}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn wait_for_host_request(
    events: &std::sync::mpsc::Receiver<PluginHostEvent>,
    method: &str,
) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let PluginHostEvent::HostRequest {
            id,
            method: requested,
            ..
        } = event
        {
            if requested == method {
                return id;
            }
        }
    }
}

fn wait_for_invocation_error(events: &std::sync::mpsc::Receiver<PluginHostEvent>) -> PluginError {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let PluginHostEvent::InvocationFinished { result, .. } = event {
            return result.unwrap_err();
        }
    }
}

fn wait_for_invocation_success(
    events: &std::sync::mpsc::Receiver<PluginHostEvent>,
) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let PluginHostEvent::InvocationFinished { result, .. } = event {
            return result.unwrap();
        }
    }
}

fn wait_for_status(handle: &WasmWorkerHandle, expected: PluginStatus) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if handle.status() == expected {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn rejects_components_above_the_aggregate_memory_limit() {
    let plugin = plugin_with("aggregate-memory-limit.wasm");
    let dir = plugin.dir.clone();
    let (handle, events_rx) = start(plugin, CapabilityRegistry::default());
    handle
        .invoke(
            6,
            "ping".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(
        error
            .to_string()
            .contains("resource limit exceeded: memory count too high at 2"),
        "{error}"
    );
    assert!(matches!(
        handle.status(),
        PluginStatus::Backoff { .. } | PluginStatus::Disabled
    ));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn discards_the_store_after_a_wall_clock_trap() {
    let mut plugin = plugin_with("loop.wasm");
    let dir = plugin.dir.clone();
    let hash = WasmRuntime::new()
        .unwrap()
        .inspect(&fixture("loop.wasm"), None, &[])
        .unwrap()
        .hash;
    plugin.computed_hash = Some(hash);
    let (handle, events_rx) = start(plugin, CapabilityRegistry::default());
    handle
        .invoke(
            5,
            "loop".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert_eq!(error, PluginError::Timeout);
    std::fs::write(dir.join("plugin.wasm"), b"changed").unwrap();
    std::thread::sleep(Duration::from_millis(400));
    handle
        .invoke(
            6,
            "loop".to_string(),
            json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let error = wait_for_invocation_error(&events_rx);
    assert!(error.to_string().contains("hash changed"), "{error}");
    let _ = std::fs::remove_dir_all(dir);
}
