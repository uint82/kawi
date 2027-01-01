use serde_json::json;

use crate::support::{assert_failure, Project};

#[test]
fn an_invocation_that_exceeds_the_manifest_timeout_fails_cleanly() {
    let project = Project::new("invocation-timeout");
    project.install("loop.wasm", "timeout_ms = 100\n");
    project.write_case(
        "timeout.json",
        &json!({
            "steps": [{ "invoke": "spin", "expect": { "ok": null } }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/timeout.json - timeout"),
        "{output}"
    );
    assert!(
        output.contains(
            "step 1 (invoke): expected ok null, got harness failure: plugin request timed out; raise timeout_ms in plugin.toml or return from the handler sooner"
        ),
        "{output}"
    );
    assert!(output.contains("plugin status:"), "{output}");
}

#[test]
fn a_trapped_invocation_fails_cleanly() {
    let project = Project::new("invocation-trap");
    project.install("trap-once.wasm", "timeout_ms = 5000\n");
    project.write_case(
        "trap.json",
        &json!({
            "steps": [{ "invoke": "trap", "expect": { "ok": null } }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(output.contains("FAIL tests/trap.json - trap"), "{output}");
    assert!(
        output.contains("step 1 (invoke): expected ok null, got harness failure: plugin trapped:"),
        "{output}"
    );
    assert!(
        output.contains("fix the trap and rebuild the plugin"),
        "{output}"
    );
    assert!(output.contains("plugin status:"), "{output}");
}

#[test]
fn inspect_reports_a_malformed_manifest_as_a_load_failure() {
    let project = Project::new("inspect-malformed");
    project.write_manifest("name = [");
    let root = project.root().to_str().unwrap();
    let output = assert_failure(project.run_with_env(&["plugin", "inspect", root], &[]));

    assert!(output.contains("TOML parse error"), "{output}");
    assert!(output.contains("plugin.toml"), "{output}");
    assert!(output.contains("cannot be loaded"), "{output}");
    assert!(!output.contains("no plugin manifest found"), "{output}");
}

#[test]
fn inspect_reports_a_missing_manifest_with_the_directory() {
    let project = Project::new("inspect-missing");
    let root = project.root().to_str().unwrap();
    let output = assert_failure(project.run_with_env(&["plugin", "inspect", root], &[]));

    assert!(output.contains("no plugin manifest found in"), "{output}");
    assert!(
        output.contains(
            &project
                .root()
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        ),
        "{output}"
    );
}
