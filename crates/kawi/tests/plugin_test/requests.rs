use serde_json::json;

use crate::support::{assert_failure, assert_success, Project, ORDERING_CAPABILITIES};

#[test]
fn a_plugin_rpc_error_matches_its_code_and_message() {
    let project = Project::new("rpc-error");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "fail.json",
        &json!({
            "replies": {},
            "steps": [{
                "invoke": "fail",
                "expect": { "error": { "code": "PLUGIN_ERROR", "message": "wrap failed" } }
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/fail.json"), "{output}");
}

#[test]
fn a_revoked_write_capability_denies_the_edit_request() {
    let project = Project::new("revoked-write");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "denied.json",
        &json!({
            "name": "denied write does not apply an edit",
            "revoke": ["editor.write"],
            "replies": {
                "editor.get_state": [{
                    "ok": {
                        "buffer": 1,
                        "revision": 7,
                        "path": null,
                        "language": "rust",
                        "mode": "normal",
                        "cursor": { "line": 0, "byte_column": 0 },
                        "selection": null,
                        "text": null
                    }
                }],
                "editor.get_lines": [{
                    "ok": {
                        "buffer": 1,
                        "revision": 7,
                        "start_line": 0,
                        "lines": ["hello world"]
                    }
                }]
            },
            "steps": [{
                "invoke": "wrap",
                "expect": { "error": { "code": "CAPABILITY_DENIED" } },
                "requests": [
                    "editor.get_state",
                    "editor.get_lines",
                    { "method": "editor.apply_edit", "denied": true }
                ]
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/denied.json"), "{output}");
}

#[test]
fn an_unscripted_request_fails_the_step_with_its_method() {
    let project = Project::new("unexpected-request");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "notice.json",
        &json!({
            "steps": [{
                "invoke": "notice",
                "expect": { "error": { "code": "INTERNAL_ERROR" } }
            }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("step 1 (invoke):"), "{output}");
    assert!(
        output.contains("unexpected host request: ui.message"),
        "{output}"
    );
}
