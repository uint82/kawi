use serde_json::json;

use kawi_plugin::NotifyOutcome;

use super::super::model::{Action, Callback};
use super::{one_step, step_error};

#[test]
fn event_accepts_shorthand_payload_and_delivery_outcome() {
    let shorthand = one_step(json!({
        "event": "buffer_changed", "expect": "Queued"
    }))
    .unwrap();
    match shorthand.action {
        Action::Event {
            event,
            payload,
            expect,
        } => {
            assert_eq!(event, "buffer_changed");
            assert_eq!(payload, json!(null));
            assert_eq!(expect, NotifyOutcome::Queued);
        }
        _ => panic!("expected event"),
    }

    let structured = one_step(json!({
        "event": {
            "event": "diagnostics_changed",
            "payload": { "uri": "a.rs" },
            "expect": "not_running"
        }
    }))
    .unwrap();
    match structured.action {
        Action::Event {
            payload, expect, ..
        } => {
            assert_eq!(payload, json!({ "uri": "a.rs" }));
            assert_eq!(expect, NotifyOutcome::NotRunning);
        }
        _ => panic!("expected event"),
    }
}

#[test]
fn event_rejects_callback_only_unknown_and_bad_outcomes() {
    assert_eq!(
        step_error(json!({ "event": "user", "expect": "queued" })),
        "steps[0].event.event: user is callback-only and cannot be delivered via on_event"
    );
    assert_eq!(
        step_error(json!({ "event": "telepathy", "expect": "queued" })),
        "steps[0].event.event: unknown event: telepathy"
    );
    assert_eq!(
        step_error(json!({ "event": "buffer_changed", "expect": "maybe" })),
        "steps[0].event.expect: unknown delivery outcome: maybe (expected Queued, NotRunning, NotSubscribed, Denied, or Overflow)"
    );
    assert_eq!(
        step_error(json!({ "event": "buffer_changed", "expect": 1 })),
        "steps[0].event.expect: expected delivery outcome string"
    );
}

#[test]
fn callback_accepts_step_and_inline_expectations() {
    let step_expect = one_step(json!({
        "callback": { "autocmd": { "registration": 3, "event": "user" } },
        "expect": "not_subscribed"
    }))
    .unwrap();
    match step_expect.action {
        Action::Callback {
            callback:
                Callback::Autocmd {
                    registration,
                    event,
                    payload,
                },
            expect,
        } => {
            assert_eq!(registration, 3);
            assert_eq!(event, "user");
            assert_eq!(payload, json!(null));
            assert_eq!(expect, NotifyOutcome::NotSubscribed);
        }
        _ => panic!("expected autocmd callback"),
    }

    let inline = one_step(json!({
        "callback": {
            "timer": { "timer": 9, "payload": "tick" },
            "expect": "Denied"
        }
    }))
    .unwrap();
    match inline.action {
        Action::Callback {
            callback: Callback::Timer { timer, payload },
            expect,
        } => {
            assert_eq!(timer, 9);
            assert_eq!(payload.as_deref(), Some("tick"));
            assert_eq!(expect, NotifyOutcome::Denied);
        }
        _ => panic!("expected timer callback"),
    }

    let job = one_step(json!({
        "callback": { "process_job": { "job": 2 } },
        "expect": "overflow"
    }))
    .unwrap();
    assert!(matches!(
        job.action,
        Action::Callback {
            callback: Callback::ProcessJob { job: 2 },
            expect: NotifyOutcome::Overflow
        }
    ));
}

#[test]
fn callback_rejects_ambiguous_and_duplicate_expectations() {
    assert_eq!(
        step_error(json!({
            "callback": {
                "autocmd": { "registration": 1, "event": "user" },
                "expect": "queued"
            },
            "expect": "queued"
        })),
        "steps[0].callback: expect specified both inside callback and on step"
    );
    assert_eq!(
        step_error(json!({
            "callback": { "timer": { "timer": 1 } }
        })),
        "steps[0].callback: missing field \"expect\""
    );
    assert_eq!(
        step_error(json!({
            "callback": { "process-job": { "job": 1 }, "process_job": { "job": 1 } },
            "expect": "queued"
        })),
        "steps[0].callback: duplicate process-job callback variant"
    );
    assert_eq!(
        step_error(json!({
            "callback": { "timer": { "timer": 1, "payload": 5 } },
            "expect": "queued"
        })),
        "steps[0].callback.timer.payload: expected string or null"
    );
    assert_eq!(
        step_error(json!({
            "callback": { "autocmd": { "registration": 1, "event": "missing" } },
            "expect": "queued"
        })),
        "steps[0].callback.autocmd.event: unknown event: missing"
    );
}
