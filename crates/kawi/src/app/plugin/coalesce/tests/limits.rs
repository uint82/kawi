use super::*;

fn delivered_runtime() -> (PluginRuntime, (String, u64)) {
    let mut runtime = PluginRuntime::default();
    let key = ("events".to_string(), 1);
    runtime.last_delivered.insert(key.clone(), 1);
    (runtime, key)
}

fn payload_with_changes(count: usize) -> ChangePayload {
    ChangePayload {
        origin: "user".to_string(),
        full_resync: false,
        changes: vec![edit(); count],
    }
}

#[test]
fn first_coalesced_batch_keeps_changes_at_the_cap() {
    let (mut runtime, key) = delivered_runtime();
    runtime.queue_buffer_change(
        "events",
        0,
        &buffer(2),
        Instant::now(),
        payload_with_changes(MAX_PENDING_CHANGES),
    );
    let pending = runtime.pending.get(&key).unwrap();
    assert_eq!(pending.changes.len(), MAX_PENDING_CHANGES);
    assert!(!pending.full_resync);
}

#[test]
fn first_coalesced_batch_forces_resync_past_the_cap() {
    let (mut runtime, key) = delivered_runtime();
    runtime.queue_buffer_change(
        "events",
        0,
        &buffer(2),
        Instant::now(),
        payload_with_changes(MAX_PENDING_CHANGES + 1),
    );
    let pending = runtime.pending.get(&key).unwrap();
    assert!(pending.full_resync);
    assert!(pending.changes.is_empty());
}

#[test]
fn later_batch_keeps_changes_within_the_cap() {
    let (mut runtime, key) = delivered_runtime();
    let now = Instant::now();
    runtime.queue_buffer_change("events", 0, &buffer(2), now, payload_with_changes(1));
    runtime.queue_buffer_change(
        "events",
        0,
        &buffer(3),
        now,
        payload_with_changes(MAX_PENDING_CHANGES - 1),
    );
    let pending = runtime.pending.get(&key).unwrap();
    assert_eq!(pending.changes.len(), MAX_PENDING_CHANGES);
    assert!(!pending.full_resync);
}

#[test]
fn later_batch_forces_resync_past_the_cap() {
    let (mut runtime, key) = delivered_runtime();
    let now = Instant::now();
    runtime.queue_buffer_change("events", 0, &buffer(2), now, payload_with_changes(1));
    runtime.queue_buffer_change(
        "events",
        0,
        &buffer(3),
        now,
        payload_with_changes(MAX_PENDING_CHANGES),
    );
    let pending = runtime.pending.get(&key).unwrap();
    assert!(pending.full_resync);
    assert!(pending.changes.is_empty());
}
