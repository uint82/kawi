use serde_json::json;

use super::model::{Action, ResultExpect, Step};
use super::test_support::parse_case;

fn one_step(value: serde_json::Value) -> Result<Step, String> {
    let mut case = parse_case(json!({ "steps": [value] }))?;
    Ok(case.steps.remove(0))
}

fn step_error(value: serde_json::Value) -> String {
    match one_step(value) {
        Ok(_) => panic!("expected parse failure"),
        Err(message) => message,
    }
}

#[test]
fn start_accepts_shorthand_and_structured_forms() {
    let shorthand = one_step(json!({
        "start": "search", "handle": "run", "args": ["query"]
    }))
    .unwrap();
    match shorthand.action {
        Action::Start {
            command,
            handle,
            args,
        } => {
            assert_eq!(command, "search");
            assert_eq!(handle, "run");
            assert_eq!(args, json!(["query"]));
        }
        _ => panic!("expected start"),
    }

    let structured = one_step(json!({
        "start": { "command": "search", "handle": "run" }
    }))
    .unwrap();
    match structured.action {
        Action::Start { args, .. } => assert_eq!(args, json!(null)),
        _ => panic!("expected start"),
    }
}

#[test]
fn steps_reject_missing_conflicting_and_unknown_actions() {
    assert_eq!(
        step_error(json!({})),
        "steps[0]: expected exactly one action"
    );
    assert_eq!(
        step_error(json!({ "release": "one", "finish": "two", "expect": { "ok": null } })),
        "steps[0]: expected exactly one action"
    );
    assert_eq!(
        step_error(json!({ "start": "search" })),
        "steps[0].start: missing field \"handle\""
    );
    assert_eq!(
        step_error(json!({ "start": { "command": "search", "handle": "run", "extra": 1 } })),
        "steps[0].start: unknown field \"extra\""
    );
    assert_eq!(
        step_error(json!({ "start": "search", "handle": "run", "command": "other" })),
        "steps[0]: unknown field \"command\""
    );
}

#[test]
fn finish_consumes_handle_and_expects_ok_or_error() {
    let shorthand = one_step(json!({
        "finish": "run", "expect": { "ok": { "count": 2 } }
    }))
    .unwrap();
    match shorthand.action {
        Action::Finish { handle, expect } => {
            assert_eq!(handle, "run");
            assert!(matches!(expect, ResultExpect::Ok(value) if value == json!({ "count": 2 })));
        }
        _ => panic!("expected finish"),
    }

    let structured = one_step(json!({
        "finish": { "handle": "run", "expect": { "error": "PLUGIN_ERROR" } }
    }))
    .unwrap();
    match structured.action {
        Action::Finish {
            expect: ResultExpect::Error(spec),
            ..
        } => {
            assert_eq!(spec.label, "PLUGIN_ERROR");
        }
        _ => panic!("expected finish error"),
    }
}

#[test]
fn result_expect_requires_exactly_one_outcome_key() {
    assert_eq!(
        step_error(json!({ "finish": "run", "expect": {} })),
        "steps[0].finish.expect: expected exactly one of ok or error"
    );
    assert_eq!(
        step_error(json!({ "invoke": "ping", "expect": { "ok": null, "error": "PLUGIN_ERROR" } })),
        "steps[0].invoke.expect: expected exactly one of ok or error"
    );
    assert_eq!(
        step_error(json!({ "invoke": "ping", "expect": { "ok": null, "extra": 1 } })),
        "steps[0].invoke.expect: unknown field \"extra\""
    );
}

#[test]
fn invoke_accepts_shorthand_and_structured_forms() {
    let shorthand = one_step(json!({
        "invoke": "ping", "args": [1], "expect": { "ok": "pong" }
    }))
    .unwrap();
    match shorthand.action {
        Action::Invoke {
            command,
            args,
            expect,
        } => {
            assert_eq!(command, "ping");
            assert_eq!(args, json!([1]));
            assert!(matches!(expect, ResultExpect::Ok(value) if value == json!("pong")));
        }
        _ => panic!("expected invoke"),
    }

    let structured = one_step(json!({
        "invoke": {
            "command": "ping",
            "args": [2],
            "expect": { "error": { "code": "PLUGIN_ERROR", "message": "boom" } }
        }
    }))
    .unwrap();
    match structured.action {
        Action::Invoke {
            expect: ResultExpect::Error(spec),
            ..
        } => {
            assert_eq!(spec.code, kawi_plugin::PLUGIN_ERROR);
            assert_eq!(spec.message.as_deref(), Some("boom"));
        }
        _ => panic!("expected invoke error"),
    }
}

#[test]
fn release_accepts_only_nonempty_handle_names() {
    let step = one_step(json!({ "release": "run" })).unwrap();
    assert!(matches!(step.action, Action::Release(name) if name == "run"));
    assert_eq!(
        step_error(json!({ "release": "" })),
        "steps[0].release: must not be empty"
    );
    assert_eq!(
        step_error(json!({ "release": { "handle": "run" } })),
        "steps[0].release: expected string"
    );
}

mod event_tests;
mod job_tests;
mod request_tests;
