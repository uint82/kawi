use serde_json::json;

use crate::support::{
    assert_failure, assert_success, Project, AUTOCMDS_BODY, ORDERING_CAPABILITIES,
};

#[test]
fn an_autocmd_callback_records_the_user_event() {
    let project = Project::new("autocmd-callback");
    project.install("autocmds.wasm", AUTOCMDS_BODY);
    let target = json!({ "scope": "plugin", "buffer": null, "window": null });
    project.write_case(
        "user.json",
        &json!({
            "replies": {
                "autocmd.register": [{
                    "ok": {
                        "id": 42,
                        "event": "user",
                        "pattern": "custom",
                        "buffer": null,
                        "once": false
                    }
                }],
                "variable.set": [
                    { "ok": null },
                    { "ok": null },
                    { "ok": null },
                    { "ok": null }
                ],
                "ui.message": [{ "ok": null }, { "ok": null }, { "ok": null }]
            },
            "steps": [
                {
                    "invoke": "register-user",
                    "expect": { "ok": "42" },
                    "requests": [
                        {
                            "method": "autocmd.register",
                            "params": {
                                "event": "user",
                                "pattern": "custom",
                                "buffer": null,
                                "once": false
                            }
                        },
                        { "method": "ui.message", "params": { "message": "42" } }
                    ]
                },
                {
                    "invoke": "record",
                    "expect": { "ok": null },
                    "requests": [
                        {
                            "method": "variable.set",
                            "params": { "target": target, "key": "count", "value": 0 }
                        },
                        {
                            "method": "variable.set",
                            "params": { "target": target, "key": "last", "value": "" }
                        },
                        { "method": "ui.message", "params": { "message": "recording" } }
                    ]
                },
                {
                    "callback": {
                        "autocmd": {
                            "registration": 42,
                            "event": "user",
                            "payload": { "name": "custom", "payload": "data" }
                        }
                    },
                    "expect": "Queued",
                    "requests": [
                        {
                            "method": "variable.set",
                            "params": { "target": target, "key": "count", "value": 1 }
                        },
                        {
                            "method": "variable.set",
                            "params": {
                                "target": target,
                                "key": "last",
                                "value": "42:user:custom:data"
                            }
                        }
                    ]
                },
                {
                    "invoke": "last",
                    "expect": { "ok": "42:user:custom:data" },
                    "requests": [{
                        "method": "ui.message",
                        "params": { "message": "42:user:custom:data" }
                    }]
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/user.json"), "{output}");
}

#[test]
fn a_revoked_autocmd_capability_denies_the_callback() {
    let project = Project::new("denied-autocmd");
    project.install("autocmds.wasm", AUTOCMDS_BODY);
    project.write_case(
        "denied.json",
        &json!({
            "revoke": ["editor.autocmds"],
            "steps": [{
                "callback": {
                    "autocmd": {
                        "registration": 42,
                        "event": "user",
                        "payload": { "name": "custom", "payload": "data" }
                    }
                },
                "expect": "Denied"
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/denied.json"), "{output}");
}

#[test]
fn a_timer_after_request_and_callback_are_delivered() {
    let project = Project::new("timer-callback");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "timer.json",
        &json!({
            "replies": {
                "timer.after": [{ "ok": 5 }]
            },
            "steps": [
                {
                    "invoke": "timer",
                    "expect": { "ok": null },
                    "requests": [{
                        "method": "timer.after",
                        "params": { "delay_ms": 2000, "payload": "timer-tick" }
                    }]
                },
                {
                    "callback": { "timer": { "timer": 5, "payload": "timer-tick" } },
                    "expect": "Queued"
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/timer.json"), "{output}");
}

#[test]
fn a_timer_callback_can_send_a_message() {
    let project = Project::new("timer-message");
    project.install("autocmds.wasm", AUTOCMDS_BODY);
    project.write_case(
        "timer.json",
        &json!({
            "replies": { "ui.message": [{ "ok": null }] },
            "steps": [{
                "callback": { "timer": { "timer": 5, "payload": "timer-tick" } },
                "expect": "Queued",
                "requests": [{ "method": "ui.message", "params": { "message": "timer" } }]
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/timer.json"), "{output}");
}

#[test]
fn a_revoked_schedule_capability_denies_timer_callbacks() {
    let project = Project::new("denied-timer");
    project.install("autocmds.wasm", AUTOCMDS_BODY);
    project.write_case(
        "denied.json",
        &json!({
            "revoke": ["editor.schedule"],
            "steps": [{
                "callback": { "timer": { "timer": 5, "payload": "timer-tick" } },
                "expect": "Denied"
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/denied.json"), "{output}");
}

#[test]
fn a_callback_while_an_invocation_is_active_fails_the_step() {
    let project = Project::new("callback-while-active");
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
                    "callback": { "timer": { "timer": 5, "payload": "timer-tick" } },
                    "expect": "Queued"
                }
            ]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 2 (callback):"), "{output}");
    assert!(
        output.contains("cannot deliver a callback while invocation handle notice is active"),
        "{output}"
    );
}
