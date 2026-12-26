use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;

const CALLBACK_EVENTS: &[(&str, Capability)] = &[
    ("buffer_opened", Capability::EditorRead),
    ("file_opened", Capability::EditorRead),
    ("buffer_closed", Capability::EditorRead),
    ("file_saved", Capability::EditorRead),
    ("buffer_enter", Capability::EditorBuffers),
    ("buffer_leave", Capability::EditorBuffers),
    ("cursor_moved", Capability::EditorControl),
    ("selection_changed", Capability::EditorControl),
    ("mode_changed", Capability::EditorRead),
    ("diagnostics_changed", Capability::DiagnosticsRead),
    ("window_created", Capability::EditorWindows),
    ("window_enter", Capability::EditorWindows),
    ("window_leave", Capability::EditorWindows),
    ("window_closed", Capability::EditorWindows),
    ("focus_gained", Capability::EditorWindows),
    ("focus_lost", Capability::EditorWindows),
    ("language_changed", Capability::EditorRead),
    ("user", Capability::EditorAutocmds),
];

#[test]
fn revoking_an_event_capability_drops_every_queued_callback_kind() {
    for (event, capability) in CALLBACK_EVENTS {
        let fixture = start_autocmds_with(&[
            Capability::EditorRead,
            Capability::EditorBuffers,
            Capability::EditorControl,
            Capability::DiagnosticsRead,
            Capability::EditorWindows,
        ]);
        let blocked = block_on_count(&fixture, 1);
        assert_eq!(
            fixture
                .handle
                .callback(7, event, callback_payload(event))
                .unwrap(),
            NotifyOutcome::Queued,
            "{event} callback was not queued"
        );
        revoke(&fixture.capabilities, &fixture.name, *capability);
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
        assert_eq!(message, json!(""), "{event} callback ran after revocation");
        fixture.handle.respond(id, Ok(json!(null))).unwrap();
        assert_eq!(
            next_invocation(&fixture.events).unwrap(),
            json!(""),
            "{event} callback ran after revocation"
        );
        drop(fixture.handle);
        let _ = std::fs::remove_dir_all(fixture.dir);
    }
}

fn callback_payload(event: &str) -> Value {
    match event {
        "buffer_opened" => json!({"buffer": 1, "path": null, "language": null, "revision": 1}),
        "file_opened" => {
            json!({"buffer": 1, "path": "src/main.rs", "language": "rust", "revision": 1})
        }
        "buffer_closed" | "buffer_leave" => json!({"buffer": 1, "path": null}),
        "file_saved" => json!({"buffer": 1, "path": null, "revision": 1}),
        "buffer_enter" => json!({"buffer": 1, "path": null, "language": null, "revision": 1}),
        "cursor_moved" => {
            json!({"buffer": 1, "cursor": {"line": 0, "byte_column": 0}, "selection": null})
        }
        "selection_changed" => json!({"buffer": 1, "selection": null}),
        "mode_changed" => json!({"buffer": 1, "from": "normal", "to": "insert"}),
        "diagnostics_changed" => {
            json!({"buffer": null, "path": "src/main.rs", "revision": 1, "diagnostics": []})
        }
        "window_created" | "window_closed" | "window_enter" | "window_leave" | "focus_gained"
        | "focus_lost" => {
            json!({"window": 1, "buffer": 1})
        }
        "language_changed" => {
            json!({"buffer": 1, "path": null, "previous": null, "language": null})
        }
        "user" => json!({"name": "custom", "payload": "data"}),
        _ => panic!("missing callback payload for {event}"),
    }
}

#[test]
fn overflowing_the_worker_command_queue_drops_callbacks() {
    let fixture = start_autocmds();
    let blocked = block_on_count(&fixture, 1);
    for _ in 0..super::super::COMMAND_QUEUE {
        assert_eq!(
            fixture
                .handle
                .callback(7, "user", json!({"name": "custom", "payload": "queued"}))
                .unwrap(),
            NotifyOutcome::Queued
        );
    }
    assert_eq!(
        fixture
            .handle
            .callback(7, "user", json!({"name": "custom", "payload": "overflow"}))
            .unwrap(),
        NotifyOutcome::Overflow
    );
    fixture.handle.respond(blocked, Ok(json!(null))).unwrap();
    drop(fixture.handle);
    let _ = std::fs::remove_dir_all(fixture.dir);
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
