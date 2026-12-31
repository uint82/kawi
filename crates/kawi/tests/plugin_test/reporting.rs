use serde_json::json;

use crate::support::{assert_failure, Project, ORDERING_CAPABILITIES};

fn install_ordering(project: &Project) {
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
}

#[test]
fn a_failure_reports_its_case_step_status_and_remaining_files() {
    let project = Project::new("failure-report");
    install_ordering(&project);
    project.write_case(
        "a-pass.json",
        &json!({
            "replies": { "ui.message": [{ "ok": null }] },
            "steps": [{ "invoke": "notice", "expect": { "ok": null } }]
        }),
    );
    project.write_case(
        "b-fail.json",
        &json!({
            "name": "notice returns null",
            "replies": { "ui.message": [{ "ok": null }] },
            "steps": [{
                "invoke": "notice",
                "expect": { "ok": "other" }
            }]
        }),
    );
    project.write_case("c-never.json", &json!({ "steps": [] }));

    let output = assert_failure(project.run_test());
    assert!(output.contains("ok tests/a-pass.json"), "{output}");
    assert!(
        output.contains("FAIL tests/b-fail.json - notice returns null"),
        "{output}"
    );
    assert!(
        output.contains("  step 1 (invoke): expected ok \"other\", got ok null"),
        "{output}"
    );
    assert!(output.contains("  plugin status: Ready"), "{output}");
    assert!(
        output.contains("test result: FAILED. 1 passed, 1 failed, 1 remaining"),
        "{output}"
    );
    assert!(!output.contains("c-never.json"), "{output}");
}

#[test]
fn malformed_json_names_the_file_and_case() {
    let project = Project::new("broken-json");
    install_ordering(&project);
    project.write_raw_case("broken.json", "{ \"steps\": [");

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/broken.json - broken"),
        "{output}"
    );
    assert!(output.contains("invalid case JSON:"), "{output}");
    assert!(
        output.contains("test result: FAILED. 0 passed, 1 failed, 0 remaining"),
        "{output}"
    );
}

#[test]
fn an_unknown_case_field_is_rejected_before_start() {
    let project = Project::new("unknown-field");
    install_ordering(&project);
    project.write_raw_case(
        "unknown-field.json",
        r#"{ "steps": [], "unexpected": true }"#,
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("invalid case: case: unknown field \"unexpected\""),
        "{output}"
    );
}

#[test]
fn an_unknown_capability_is_rejected_before_start() {
    let project = Project::new("unknown-capability");
    install_ordering(&project);
    project.write_case(
        "unknown-capability.json",
        &json!({ "revoke": ["net.read"], "steps": [] }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("invalid case: case.revoke[0]: unknown capability: net.read"),
        "{output}"
    );
}

#[test]
fn an_unknown_error_name_is_rejected_before_start() {
    let project = Project::new("unknown-error");
    install_ordering(&project);
    project.write_case(
        "unknown-error.json",
        &json!({
            "steps": [{
                "invoke": "notice",
                "expect": { "error": "NOT_A_CODE" }
            }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output
            .contains("invalid case: steps[0].invoke.expect.error: unknown error code: NOT_A_CODE"),
        "{output}"
    );
}

#[test]
fn an_unused_scripted_reply_fails_at_the_end_of_the_case() {
    let project = Project::new("unused-reply");
    install_ordering(&project);
    project.write_case(
        "unused.json",
        &json!({
            "replies": {
                "ui.message": [{ "ok": null }, { "ok": null }]
            },
            "steps": [{ "invoke": "notice", "expect": { "ok": null } }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("unused scripted replies: ui.message (1)"),
        "{output}"
    );
}

#[test]
fn an_unfinished_invocation_fails_at_the_end_of_the_case() {
    let project = Project::new("unfinished-invocation");
    install_ordering(&project);
    project.write_case(
        "unfinished.json",
        &json!({
            "replies": {
                "ui.message": [{ "hold": "send", "ok": null }]
            },
            "steps": [{ "start": "notice", "handle": "notice" }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/unfinished.json - unfinished"),
        "{output}"
    );
    assert!(
        output.contains("unfinished invocation handle notice"),
        "{output}"
    );
    assert!(!output.contains("step 1"), "{output}");
}
