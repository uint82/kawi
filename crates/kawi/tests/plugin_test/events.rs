use serde_json::json;

use crate::support::{assert_failure, assert_success, Project, EVENTS_BODY, ORDERING_CAPABILITIES};

#[test]
fn a_subscribed_event_is_queued_and_handled() {
    let project = Project::new("queued-event");
    project.install("events.wasm", EVENTS_BODY);
    project.write_case(
        "changed.json",
        &json!({
            "replies": { "ui.message": [{ "ok": null }] },
            "steps": [{
                "event": "buffer_changed",
                "payload": {
                    "buffer": 1,
                    "revision": 2,
                    "previous_revision": 1,
                    "origin": "user",
                    "full_resync": false,
                    "changes": []
                },
                "expect": "Queued",
                "requests": ["ui.message"]
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/changed.json"), "{output}");
}

#[test]
fn an_unsubscribed_event_is_not_delivered() {
    let project = Project::new("unsubscribed-event");
    project.install("events.wasm", EVENTS_BODY);
    project.write_case(
        "saved.json",
        &json!({
            "steps": [{
                "event": "file_saved",
                "payload": { "buffer": 1, "path": null, "revision": 1 },
                "expect": "NotSubscribed"
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/saved.json"), "{output}");
}

#[test]
fn a_revoked_read_capability_denies_event_delivery() {
    let project = Project::new("denied-event");
    project.install("events.wasm", EVENTS_BODY);
    project.write_case(
        "changed.json",
        &json!({
            "revoke": ["editor.read"],
            "steps": [{
                "event": "buffer_changed",
                "payload": {
                    "buffer": 1,
                    "revision": 2,
                    "previous_revision": 1,
                    "origin": "user",
                    "full_resync": false,
                    "changes": []
                },
                "expect": "Denied"
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/changed.json"), "{output}");
}

#[test]
fn an_event_while_an_invocation_is_active_fails_the_step() {
    let project = Project::new("event-while-active");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "active.json",
        &json!({
            "replies": {
                "ui.message": [{ "hold": "send", "ok": null }]
            },
            "steps": [
                { "start": "notice", "handle": "notice" },
                {
                    "event": "buffer_changed",
                    "payload": {
                        "buffer": 1,
                        "revision": 2,
                        "previous_revision": 1,
                        "origin": "user",
                        "full_resync": false,
                        "changes": []
                    },
                    "expect": "Queued"
                }
            ]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 2 (event):"), "{output}");
    assert!(
        output.contains("cannot deliver an event while invocation handle notice is active"),
        "{output}"
    );
}
