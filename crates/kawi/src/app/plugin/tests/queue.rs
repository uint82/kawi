use std::time::{Duration, Instant};

use serde_json::json;

use super::super::coalesce::PendingBufferEvent;
use super::super::queue::{QueueOutcome, QueuedInvocation, MAX_QUEUED_INVOCATIONS};
use crate::app::plugin::{PluginCommandTarget, PluginRuntime};

fn queue_invocation(runtime: &mut PluginRuntime, command: &str, enqueued: Instant) {
    runtime
        .queues
        .entry("queue".to_string())
        .or_default()
        .push_back(QueuedInvocation {
            plugin: "queue".to_string(),
            command: command.to_string(),
            args: json!(null),
            enqueued,
            tickets: Vec::new(),
        });
}

fn pending_event(due: Instant) -> PendingBufferEvent {
    PendingBufferEvent {
        revision: 1,
        previous_revision: 0,
        origin: "user".to_string(),
        full_resync: false,
        changes: Vec::new(),
        due,
    }
}

#[test]
fn pending_deadline_reports_the_oldest_queued_expiry() {
    let mut runtime = PluginRuntime::default();
    let now = Instant::now();
    runtime.queue_wait_override = Some(Duration::from_millis(50));
    queue_invocation(&mut runtime, "old", now - Duration::from_millis(20));
    queue_invocation(&mut runtime, "new", now);
    assert_eq!(
        runtime.pending_deadline(now),
        Some(Duration::from_millis(30))
    );
}

#[test]
fn pending_deadline_prefers_a_pending_event_earlier_than_queue_expiry() {
    let mut runtime = PluginRuntime::default();
    let now = Instant::now();
    runtime.queue_wait_override = Some(Duration::from_millis(50));
    queue_invocation(&mut runtime, "run", now);
    runtime.pending.insert(
        ("events".to_string(), 1),
        pending_event(now + Duration::from_millis(10)),
    );
    assert_eq!(
        runtime.pending_deadline(now),
        Some(Duration::from_millis(10))
    );
}

#[test]
fn pending_deadline_prefers_a_queue_expiry_earlier_than_a_pending_event() {
    let mut runtime = PluginRuntime::default();
    let now = Instant::now();
    runtime.queue_wait_override = Some(Duration::from_millis(20));
    queue_invocation(&mut runtime, "run", now);
    runtime.pending.insert(
        ("events".to_string(), 1),
        pending_event(now + Duration::from_millis(50)),
    );
    assert_eq!(
        runtime.pending_deadline(now),
        Some(Duration::from_millis(20))
    );
}

#[test]
fn pending_deadline_reports_an_overdue_queue_expiry_as_zero() {
    let mut runtime = PluginRuntime::default();
    let now = Instant::now();
    runtime.queue_wait_override = Some(Duration::from_millis(10));
    queue_invocation(&mut runtime, "run", now - Duration::from_millis(20));
    assert_eq!(runtime.pending_deadline(now), Some(Duration::ZERO));
}

#[test]
fn expiry_drops_only_queue_entries_past_the_wait() {
    let mut runtime = PluginRuntime::default();
    let now = Instant::now();
    runtime.queue_wait_override = Some(Duration::from_millis(20));
    queue_invocation(&mut runtime, "expired", now - Duration::from_millis(30));
    queue_invocation(&mut runtime, "fresh", now);
    let dropped = runtime.expire_queued();
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0].command, "expired");
    assert_eq!(runtime.queue_depth("queue"), 1);
}

#[test]
fn expired_queue_entries_release_all_four_slots() {
    let mut runtime = PluginRuntime {
        queue_wait_override: Some(Duration::ZERO),
        ..Default::default()
    };
    let target = runtime.take_target_slot(PluginCommandTarget {
        plugin: "queue".to_string(),
        command: "run".to_string(),
        required: Vec::new(),
        coalesce: false,
        accepts_args: true,
    });
    assert_eq!(
        runtime.enqueue_invocation(target, json!(0), None).unwrap(),
        QueueOutcome::Start
    );
    for args in 1..=MAX_QUEUED_INVOCATIONS {
        assert!(matches!(
            runtime.enqueue_invocation(target, json!(args), None),
            Ok(QueueOutcome::Queued { .. })
        ));
    }
    assert!(matches!(
        runtime.enqueue_invocation(target, json!(0), None),
        Err(kawi_plugin::PluginError::QueueFull)
    ));
    assert_eq!(
        runtime.pending_deadline(Instant::now()),
        Some(Duration::ZERO)
    );
    assert_eq!(runtime.expire_queued().len(), MAX_QUEUED_INVOCATIONS);
    assert_eq!(
        runtime.enqueue_invocation(target, json!(0), None).unwrap(),
        QueueOutcome::Queued { depth: 1 }
    );
}

#[test]
fn coalesces_a_duplicate_invocation_while_the_queue_is_full() {
    let mut runtime = PluginRuntime::default();
    let target = runtime.take_target_slot(PluginCommandTarget {
        plugin: "queue".to_string(),
        command: "run".to_string(),
        required: Vec::new(),
        coalesce: true,
        accepts_args: true,
    });
    assert_eq!(
        runtime.enqueue_invocation(target, json!(0), None).unwrap(),
        QueueOutcome::Start
    );
    for args in 1..=MAX_QUEUED_INVOCATIONS {
        assert_eq!(
            runtime
                .enqueue_invocation(target, json!(args), None)
                .unwrap(),
            QueueOutcome::Queued { depth: args }
        );
    }
    assert_eq!(
        runtime.enqueue_invocation(target, json!(1), None).unwrap(),
        QueueOutcome::Coalesced {
            depth: MAX_QUEUED_INVOCATIONS
        }
    );
    assert_eq!(runtime.queue_depth("queue"), MAX_QUEUED_INVOCATIONS);
    assert_eq!(runtime.queue_counters("queue").queued, 4);
    assert_eq!(runtime.queue_counters("queue").rejected, 0);
    assert!(matches!(
        runtime.enqueue_invocation(target, json!(99), None),
        Err(kawi_plugin::PluginError::QueueFull)
    ));
}

#[test]
fn finish_acceptance_distinguishes_tracked_and_legacy_invocations() {
    let mut runtime = PluginRuntime::default();
    runtime.in_flight.insert("queue".to_string());
    assert!(runtime.accepts_invocation_finish("queue", 3));
    runtime.track_invocation(7, "queue", "run", Vec::new());
    assert!(runtime.accepts_invocation_finish("queue", 7));
    assert!(!runtime.accepts_invocation_finish("queue", 3));
    runtime.in_flight.remove("queue");
    runtime.tracked.remove(&7);
    assert!(!runtime.accepts_invocation_finish("queue", 3));
}

#[test]
fn stopping_an_invocation_accepts_its_terminal_event() {
    use super::super::tickets::DropReason;

    let mut runtime = PluginRuntime::default();
    runtime.in_flight.insert("queue".to_string());
    runtime.track_invocation(7, "queue", "run", Vec::new());
    runtime.drop_queues(Some("queue"), DropReason::Stopped);
    assert!(runtime.accepts_invocation_finish("queue", 7));
}

#[test]
fn stale_finish_does_not_drop_a_newer_invocation_queue() {
    use kawi_plugin::{PluginError, PluginHostEvent};

    use super::common::app;

    let mut app = app();
    app.plugins.in_flight.insert("queue".to_string());
    app.plugins.track_invocation(9, "queue", "work", Vec::new());
    queue_invocation(&mut app.plugins, "queued", Instant::now());
    app.handle_plugin_event(PluginHostEvent::InvocationFinished {
        plugin: "queue".to_string(),
        request: 4,
        result: Err(PluginError::Timeout),
    });
    assert!(app.plugins.is_in_flight("queue"));
    assert!(app.plugins.tracked.contains_key(&9));
    assert_eq!(app.plugins.queue_depth("queue"), 1);
    assert!(app.plugins.ticket_failures.is_empty());
}
