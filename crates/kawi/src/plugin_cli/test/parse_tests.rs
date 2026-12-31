mod files_tests;

use std::path::Path;

use kawi_plugin::Capability;
use serde_json::json;

use super::args::parse;
use super::files;
use super::model::ReplyOutcome;
#[cfg(not(feature = "wasm"))]
use super::run;
use super::syntax::{Metadata, ParseResult};
use super::test_support::{parse_case, parse_case_named, temp_root};

fn error_message<T>(result: ParseResult<T>) -> String {
    match result {
        Ok(_) => panic!("expected parse failure"),
        Err(message) => message,
    }
}

#[test]
fn args_default_to_current_directory_and_build() {
    let options = parse(&[]).unwrap();
    assert_eq!(options.directory, Path::new("."));
    assert!(!options.no_build);
}

#[test]
fn args_parse_directory_and_no_build_in_any_order() {
    let options = parse(&["--no-build".to_string(), "plugins/demo".to_string()]).unwrap();
    assert_eq!(options.directory, Path::new("plugins/demo"));
    assert!(options.no_build);
}

#[test]
fn args_reject_unknown_and_repeated_arguments() {
    let cases = [
        (vec!["--watch"], "--watch"),
        (vec!["--no-build", "--no-build"], "--no-build"),
        (vec!["one", "two"], "two"),
    ];
    for (args, unexpected) in cases {
        let args = args.into_iter().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(
            parse(&args).unwrap_err().to_string(),
            format!("unexpected argument: {unexpected}")
        );
    }
}

#[test]
fn minimal_case_uses_file_stem_and_no_replies_or_revocation() {
    let case = parse_case_named(json!({ "steps": [] }), "ping").unwrap();
    assert_eq!(case.name, "ping");
    assert!(case.revoke.is_empty());
    assert!(case.replies.is_empty());
    assert!(case.steps.is_empty());
}

#[test]
fn case_rejects_non_object_and_unknown_fields() {
    assert_eq!(
        error_message(parse_case(json!([]))),
        "case: expected object"
    );
    assert_eq!(
        error_message(parse_case(json!({ "steps": [], "extra": true }))),
        "case: unknown field \"extra\""
    );
}

#[test]
fn case_rejects_empty_name_and_missing_steps() {
    assert_eq!(
        error_message(parse_case(json!({ "name": "", "steps": [] }))),
        "case.name: must not be empty"
    );
    assert_eq!(
        error_message(parse_case(json!({}))),
        "case: missing field \"steps\""
    );
    assert_eq!(
        error_message(parse_case(json!({ "steps": {} }))),
        "case.steps: expected array"
    );
}

#[test]
fn revoke_accepts_declared_capability_names() {
    let case = parse_case(json!({
        "revoke": ["editor.write", "ui.message"],
        "steps": []
    }))
    .unwrap();
    assert_eq!(
        case.revoke,
        vec![Capability::EditorWrite, Capability::UiMessage]
    );
}

#[test]
fn revoke_rejects_unknown_and_non_string_capabilities() {
    assert_eq!(
        error_message(parse_case(json!({ "revoke": ["telepathy"], "steps": [] }))),
        "case.revoke[0]: unknown capability: telepathy"
    );
    assert_eq!(
        error_message(parse_case(json!({ "revoke": "editor.write", "steps": [] }))),
        "case.revoke: expected array"
    );
    assert_eq!(
        error_message(parse_case(json!({ "revoke": [1], "steps": [] }))),
        "case.revoke[0]: expected string"
    );
}

#[test]
fn replies_keep_fifo_order_and_resolve_error_forms() {
    let case = parse_case(json!({
        "steps": [],
        "replies": {
            "editor.get_state": [
                { "hold": "state", "ok": { "revision": 7 } },
                { "error": "STALE_REVISION" },
                { "error": { "code": -32602, "message": "bad input", "data": { "field": "x" } } }
            ],
            "unused": []
        }
    }))
    .unwrap();
    assert!(!case.replies.contains_key("unused"));
    let replies = case.replies.get("editor.get_state").unwrap();
    assert_eq!(replies.len(), 3);

    let held = replies.front().unwrap();
    assert_eq!(held.hold.as_deref(), Some("state"));
    match &held.outcome {
        ReplyOutcome::Ok(value) => assert_eq!(value, &json!({ "revision": 7 })),
        ReplyOutcome::Error(_) => panic!("expected ok reply"),
    }

    match &replies[1].outcome {
        ReplyOutcome::Error(spec) => {
            assert_eq!(spec.code, kawi_plugin::STALE_REVISION);
            assert_eq!(spec.label, "STALE_REVISION");
            assert_eq!(spec.message, None);
            assert_eq!(spec.default_message, "Stale buffer revision");
        }
        ReplyOutcome::Ok(_) => panic!("expected error reply"),
    }

    match &replies[2].outcome {
        ReplyOutcome::Error(spec) => {
            assert_eq!(spec.code, kawi_plugin::INVALID_PARAMS);
            assert_eq!(spec.label, "INVALID_PARAMS");
            assert_eq!(spec.message.as_deref(), Some("bad input"));
            assert_eq!(spec.default_message, "Invalid params");
            assert_eq!(spec.data, Some(json!({ "field": "x" })));
        }
        ReplyOutcome::Ok(_) => panic!("expected error reply"),
    }
}

#[test]
fn replies_reject_invalid_outcomes_and_unknown_fields() {
    let cases = [
        (
            json!({}),
            "case.replies[m][0]: must define exactly one of ok or error",
        ),
        (
            json!({ "ok": null, "error": "PLUGIN_ERROR" }),
            "case.replies[m][0]: must define exactly one of ok or error",
        ),
        (
            json!({ "ok": null, "extra": 1 }),
            "case.replies[m][0]: unknown field \"extra\"",
        ),
        (
            json!({ "hold": "", "ok": null }),
            "case.replies[m][0].hold: must not be empty",
        ),
        (
            json!({ "error": "NO_SUCH_ERROR" }),
            "case.replies[m][0].error: unknown error code: NO_SUCH_ERROR",
        ),
        (
            json!({ "error": [] }),
            "case.replies[m][0].error: expected error code name, number, or object",
        ),
        (
            json!({ "error": { "code": true } }),
            "case.replies[m][0].error: expected error code name or number",
        ),
    ];
    for (reply, expected) in cases {
        let value = json!({ "steps": [], "replies": { "m": [reply] } });
        assert_eq!(error_message(parse_case(value)), expected);
    }
}

#[test]
fn replies_reject_duplicate_hold_names_across_methods() {
    let value = json!({
        "steps": [],
        "replies": {
            "a": [{ "hold": "same", "ok": null }],
            "b": [{ "hold": "same", "ok": null }]
        }
    });
    assert_eq!(
        error_message(parse_case(value)),
        "case.replies[b][0]: duplicate hold \"same\""
    );
}

#[test]
fn error_spec_accepts_numeric_codes_and_unknown_numbers() {
    let metadata = Metadata::new();
    let known = metadata
        .error_spec(&json!(kawi_plugin::PLUGIN_ERROR), "error")
        .unwrap();
    assert_eq!(known.label, "PLUGIN_ERROR");
    assert_eq!(known.default_message, "Plugin command error");

    let unknown = metadata.error_spec(&json!(12_345), "error").unwrap();
    assert_eq!(unknown.label, "error 12345");
    assert_eq!(unknown.default_message, "error 12345");
}

#[test]
fn error_spec_rejects_bad_object_fields() {
    let metadata = Metadata::new();
    assert_eq!(
        error_message(metadata.error_spec(&json!({}), "error")),
        "error: missing field \"code\""
    );
    assert_eq!(
        error_message(
            metadata.error_spec(&json!({ "code": "INVALID_PARAMS", "message": 3 }), "error")
        ),
        "error: message must be a string"
    );
    assert_eq!(
        error_message(metadata.error_spec(&json!({ "code": 1, "extra": 2 }), "error")),
        "error: unknown field \"extra\""
    );
}
