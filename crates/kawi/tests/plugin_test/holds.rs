use serde_json::json;

use crate::support::{assert_failure, assert_success, Project, ORDERING_CAPABILITIES};

#[test]
fn a_held_reply_settles_the_invocation_after_release() {
    let project = Project::new("held-release");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "notice.json",
        &json!({
            "replies": {
                "ui.message": [{ "hold": "send", "ok": null }]
            },
            "steps": [
                {
                    "start": "notice",
                    "handle": "notice",
                    "requests": ["ui.message"]
                },
                { "release": "send" },
                { "finish": "notice", "expect": { "ok": null } }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/notice.json"), "{output}");
}

#[test]
fn finish_fails_while_a_reply_is_still_held() {
    let project = Project::new("held-finish");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "notice.json",
        &json!({
            "replies": {
                "ui.message": [{ "hold": "send", "ok": null }]
            },
            "steps": [
                { "start": "notice", "handle": "notice" },
                { "finish": "notice", "expect": { "ok": null } }
            ]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 2 (finish):"), "{output}");
    assert!(
        output.contains("release its held request before finish"),
        "{output}"
    );
}

#[test]
fn releasing_an_unknown_hold_fails_the_step() {
    let project = Project::new("unknown-hold");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "notice.json",
        &json!({
            "steps": [{ "release": "missing" }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 1 (release):"), "{output}");
    assert!(output.contains("unknown hold: missing"), "{output}");
}

#[test]
fn releasing_a_hold_twice_fails_the_second_time() {
    let project = Project::new("double-release");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "notice.json",
        &json!({
            "replies": {
                "ui.message": [{ "hold": "send", "ok": null }]
            },
            "steps": [
                { "start": "notice", "handle": "notice" },
                { "release": "send" },
                { "release": "send" }
            ]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 3 (release):"), "{output}");
    assert!(
        output.contains("hold was already released: send"),
        "{output}"
    );
}
