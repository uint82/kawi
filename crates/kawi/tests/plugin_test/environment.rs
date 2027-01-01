use std::fs;

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::support::{
    assert_failure, assert_success, fixtures_dir, standard_manifest, Project, AUTOCMDS_BODY,
    ORDERING_CAPABILITIES,
};

const STALE_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[cfg(unix)]
#[test]
fn a_default_build_updates_the_component_hash_and_runs_cases() {
    let project = Project::new("default-build");
    project.write_manifest(&standard_manifest(
        "probe",
        STALE_HASH,
        ORDERING_CAPABILITIES,
    ));
    project.write_case(
        "notice.json",
        &json!({
            "replies": { "ui.message": [{ "ok": null }] },
            "steps": [{
                "invoke": "notice",
                "expect": { "ok": null },
                "requests": [{ "method": "ui.message", "params": { "message": "notice" } }]
            }]
        }),
    );
    let bytes = fs::read(fixtures_dir().join("ordering.wasm")).unwrap();
    let expected = format!("sha256:{:x}", Sha256::digest(&bytes));

    let output = assert_success(project.run_test_built("ordering.wasm"));
    assert!(
        output.contains(&format!("built plugin.wasm ({expected})")),
        "{output}"
    );
    assert!(output.contains("ok tests/notice.json"), "{output}");
    let manifest = fs::read_to_string(project.root().join("plugin.toml")).unwrap();
    assert!(
        manifest.contains(&format!("sha256 = \"{expected}\"")),
        "{manifest}"
    );
}

#[test]
fn no_build_reports_a_component_hash_mismatch() {
    let project = Project::new("no-build-mismatch");
    project.copy_fixture("ordering.wasm");
    project.write_manifest(&standard_manifest(
        "probe",
        STALE_HASH,
        ORDERING_CAPABILITIES,
    ));
    project.write_case("mismatch.json", &json!({ "steps": [] }));

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/mismatch.json - mismatch"),
        "{output}"
    );
    assert!(output.contains("activation failed"), "{output}");
    assert!(output.contains("plugin status: Disabled"), "{output}");
    assert!(
        output.contains(&format!(
            "component hash mismatch: expected sha256:{STALE_HASH}"
        )),
        "{output}"
    );
    assert!(output.contains("run kawi plugin build"), "{output}");
}

#[test]
fn a_missing_manifest_is_reported_without_running_steps() {
    let project = Project::new("missing-manifest");
    project.write_case("missing.json", &json!({ "steps": [] }));

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/missing.json - missing"),
        "{output}"
    );
    assert!(output.contains("no plugin found in directory"), "{output}");
    assert!(
        output.contains(&project.root().canonicalize().unwrap().display().to_string()),
        "{output}"
    );
    assert!(!output.contains("step 1"), "{output}");
}

#[test]
fn a_malformed_manifest_reports_the_parse_failure() {
    let project = Project::new("malformed-manifest");
    project.write_manifest("name = [");
    project.write_case("malformed.json", &json!({ "steps": [] }));

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/malformed.json - malformed"),
        "{output}"
    );
    assert!(output.contains("TOML parse error"), "{output}");
    assert!(
        output.contains(
            &project
                .root()
                .join("plugin.toml")
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        ),
        "{output}"
    );
}

#[test]
fn each_case_runs_in_a_fresh_plugin_instance() {
    let project = Project::new("case-isolation");
    project.install("autocmds.wasm", AUTOCMDS_BODY);
    project.write_case(
        "a-seed.json",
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
                "ui.message": [{ "ok": null }]
            },
            "steps": [{
                "invoke": "register-user",
                "expect": { "ok": "42" },
                "requests": ["autocmd.register", "ui.message"]
            }]
        }),
    );
    project.write_case(
        "b-check.json",
        &json!({
            "steps": [{
                "invoke": "remove",
                "expect": {
                    "error": { "code": "INVALID_PARAMS", "message": "autocmd is not registered" }
                }
            }]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/a-seed.json"), "{output}");
    assert!(output.contains("ok tests/b-check.json"), "{output}");
    assert!(output.contains("test result: ok. 2 passed"), "{output}");
}
