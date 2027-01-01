use std::path::PathBuf;

use kawi_plugin::{HostPaths, HostRequestRecord, PluginError, RpcError, STALE_REVISION};
use serde_json::{json, Map, Value};

use super::matcher;
use super::model::{ErrorSpec, RequestAssertion, RequestPattern};
use super::paths;

fn test_paths() -> HostPaths {
    HostPaths {
        plugin_dir: PathBuf::from("/plugin"),
        workspace: PathBuf::from("/workspace"),
        config: PathBuf::from("/config"),
        home: PathBuf::from("/home"),
        plugin_data: PathBuf::from("/data/plugins/demo"),
    }
}

fn record(method: &str, params: Value) -> HostRequestRecord {
    HostRequestRecord {
        method: method.to_string(),
        params,
        denied: false,
        deferred: false,
        responded: false,
        automatic: false,
        failed: false,
        unexpected: false,
    }
}

fn pattern(method: &str, params: Value) -> RequestPattern {
    RequestPattern {
        method: method.to_string(),
        params: params.as_object().cloned(),
        denied: None,
    }
}

fn rpc(code: i64, message: &str, data: Option<Value>) -> PluginError {
    PluginError::Rpc(RpcError {
        code,
        message: message.to_string(),
        data,
    })
}

fn error_spec(code: i64, message: Option<&str>, data: Option<Value>) -> ErrorSpec {
    ErrorSpec {
        code,
        label: "TEST".to_string(),
        message: message.map(str::to_string),
        default_message: "default".to_string(),
        data,
    }
}

#[test]
fn ordered_requests_match_params_subsets_and_skip_automatic_polls() {
    let mut poll = record("job.poll", json!({}));
    poll.automatic = true;
    let records = vec![
        record("editor.get_state", json!({ "revision": 4, "path": "/a" })),
        poll,
    ];
    let assertion =
        RequestAssertion::Ordered(vec![pattern("editor.get_state", json!({ "revision": 4 }))]);
    matcher::check_requests(&assertion, &records, &test_paths()).unwrap();
}

#[test]
fn unexpected_requests_fail_even_when_assertion_matches() {
    let mut records = vec![record("ui.message", json!({}))];
    records[0].unexpected = true;
    let assertion = RequestAssertion::Ordered(vec![pattern("ui.message", json!({}))]);
    assert_eq!(
        matcher::check_requests(&assertion, &records, &test_paths()).unwrap_err(),
        "unexpected host request: ui.message {} unexpected=true"
    );
}

#[test]
fn ordered_requests_report_count_and_position_mismatches() {
    let records = vec![record("a", json!({})), record("c", json!({}))];
    let count = RequestAssertion::Ordered(vec![pattern("a", json!({}))]);
    assert_eq!(
        matcher::check_requests(&count, &records, &test_paths()).unwrap_err(),
        "expected 1 request(s), got 2: expected [a {}], actual [a {}, c {}]"
    );
    let mismatch =
        RequestAssertion::Ordered(vec![pattern("a", json!({})), pattern("b", json!({}))]);
    assert_eq!(
        matcher::check_requests(&mismatch, &records, &test_paths()).unwrap_err(),
        "request 1 mismatch: expected b {}, got c {}"
    );
}

#[test]
fn unordered_requests_need_a_full_bipartite_assignment() {
    let records = vec![
        record("a", json!({ "value": "y" })),
        record("a", json!({ "value": "x" })),
    ];
    let assertion = RequestAssertion::Unordered(vec![
        pattern("a", json!({ "value": "x" })),
        pattern("a", json!({ "value": "y" })),
    ]);
    matcher::check_requests(&assertion, &records, &test_paths()).unwrap();
}

#[test]
fn unordered_requests_report_unmatched_patterns_and_denial_state() {
    let records = vec![record("a", json!({ "value": "x" }))];
    let assertion = RequestAssertion::Unordered(vec![
        pattern("a", json!({ "value": "x" })),
        pattern("b", json!({})),
    ]);
    assert_eq!(
        matcher::check_requests(&assertion, &records, &test_paths()).unwrap_err(),
        "expected 2 request(s), got 1: expected [a {\"value\":\"x\"}, b {}], actual [a {\"value\":\"x\"}]"
    );

    let denied = RequestAssertion::Unordered(vec![RequestPattern {
        method: "b".to_string(),
        params: None,
        denied: Some(true),
    }]);
    assert_eq!(
        matcher::check_requests(&denied, &records, &test_paths()).unwrap_err(),
        "unordered requests did not match: unmatched expected [b denied=true], actual [a {\"value\":\"x\"}]"
    );
}

#[test]
fn request_params_are_resolved_against_host_paths() {
    let records = vec![record(
        "fs.read",
        json!({ "path": "/workspace/a.rs", "start": 3 }),
    )];
    let assertion = RequestAssertion::Ordered(vec![pattern(
        "fs.read",
        json!({ "path": "$WORKSPACE/a.rs" }),
    )]);
    matcher::check_requests(&assertion, &records, &test_paths()).unwrap();
}

#[test]
fn request_params_match_plugin_placeholders_without_expansion() {
    let records = vec![record(
        "buffer.open",
        json!({ "path": "$WORKSPACE/beta.txt" }),
    )];
    let assertion = RequestAssertion::Ordered(vec![pattern(
        "buffer.open",
        json!({ "path": "$WORKSPACE/beta.txt" }),
    )]);
    matcher::check_requests(&assertion, &records, &test_paths()).unwrap();
}

#[test]
fn ok_expectations_compare_exact_json_after_path_resolution() {
    let paths = test_paths();
    let expect = super::model::ResultExpect::Ok(json!({ "path": "$CONFIG/init.lua" }));
    assert!(
        matcher::check_result(&expect, &Ok(json!({ "path": "/config/init.lua" })), &paths).is_ok()
    );

    assert_eq!(
        matcher::check_result(&expect, &Ok(json!({ "path": "/wrong" })), &paths).unwrap_err(),
        "expected ok {\"path\":\"/config/init.lua\"}, got ok {\"path\":\"/wrong\"}"
    );
    assert_eq!(
        matcher::check_result(&expect, &Err(PluginError::Timeout), &paths).unwrap_err(),
        "expected ok {\"path\":\"/config/init.lua\"}, got harness failure: plugin request timed out; raise timeout_ms in plugin.toml or return from the handler sooner"
    );
}

#[test]
fn error_expectations_match_rpc_code_and_optional_details() {
    let paths = test_paths();
    let mut spec = error_spec(STALE_REVISION, None, None);
    spec.data = Some(json!({ "path": "$PLUGIN_DIR/a" }));
    let actual = rpc(
        STALE_REVISION,
        "anything",
        Some(json!({ "path": "/plugin/a" })),
    );
    assert!(matcher::check_result(
        &super::model::ResultExpect::Error(spec),
        &Err(actual),
        &paths
    )
    .is_ok());

    let wrong_message = error_spec(STALE_REVISION, Some("expected text"), None);
    assert_eq!(
        matcher::check_result(
            &super::model::ResultExpect::Error(wrong_message),
            &Err(rpc(STALE_REVISION, "other text", None)),
            &paths,
        )
        .unwrap_err(),
        "expected error -32010 (TEST), got error -32010 (STALE_REVISION) message \"other text\" data none"
    );
}

#[test]
fn error_expectations_reject_harness_failures_and_wrong_codes() {
    let paths = test_paths();
    let spec = error_spec(STALE_REVISION, None, None);
    let expect = super::model::ResultExpect::Error(spec);
    assert_eq!(
        matcher::check_result(&expect, &Err(rpc(-32000, "boom", None)), &paths).unwrap_err(),
        "expected error -32010 (TEST), got error -32000 (PLUGIN_ERROR) message \"boom\" data none"
    );
    assert_eq!(
        matcher::check_result(&expect, &Err(PluginError::Trap("oops".to_string())), &paths)
            .unwrap_err(),
        "expected error -32010 (TEST), got harness failure: plugin trapped: oops; fix the trap and rebuild the plugin"
    );
}

#[test]
fn paths_replace_all_known_tokens_including_nested_values() {
    let resolved = paths::resolve_value(
        &json!({
            "plugin": "$PLUGIN_DIR/x",
            "workspace": "$WORKSPACE/x",
            "config": "$CONFIG/x",
            "home": "$HOME/x",
            "data": "$PLUGIN_DATA/x",
            "list": ["$CONFIG", 3, null],
        }),
        &test_paths(),
    );
    assert_eq!(
        resolved,
        json!({
            "plugin": "/plugin/x",
            "workspace": "/workspace/x",
            "config": "/config/x",
            "home": "/home/x",
            "data": "/data/plugins/demo/x",
            "list": ["/config", 3, null],
        })
    );
}

#[test]
fn paths_resolve_object_keys_without_touching_them() {
    let input = Map::from_iter([("$WORKSPACE".to_string(), json!("$HOME/inside"))]);
    let resolved = paths::resolve_object(&input, &test_paths());
    assert_eq!(resolved.get("$WORKSPACE"), Some(&json!("/home/inside")));
    assert_eq!(paths::resolve_string("plain", &test_paths()), "plain");
}
