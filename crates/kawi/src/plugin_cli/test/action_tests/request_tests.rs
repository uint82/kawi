use serde_json::json;

use super::super::model::RequestAssertion;
use super::{one_step, step_error};

#[test]
fn requests_parse_ordered_and_unordered_assertions() {
    let ordered = one_step(json!({
        "release": "run",
        "requests": ["editor.get_state", { "method": "ui.message", "params": { "text": "hi" }, "denied": false }]
    }))
    .unwrap();
    match ordered.requests {
        Some(RequestAssertion::Ordered(patterns)) => {
            assert_eq!(patterns[0].method, "editor.get_state");
            assert!(patterns[0].params.is_none());
            assert_eq!(patterns[1].method, "ui.message");
            assert_eq!(patterns[1].denied, Some(false));
        }
        _ => panic!("expected ordered requests"),
    }

    let unordered = one_step(json!({
        "release": "run",
        "requests": { "unordered": [{ "method": "a" }, { "method": "b", "denied": true }] }
    }))
    .unwrap();
    match unordered.requests {
        Some(RequestAssertion::Unordered(patterns)) => {
            assert_eq!(patterns.len(), 2);
        }
        _ => panic!("expected unordered requests"),
    }
}

#[test]
fn requests_reject_unknown_shapes_and_fields() {
    assert_eq!(
        step_error(json!({ "release": "run", "requests": true })),
        "steps[0].requests: expected object"
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": {} })),
        "steps[0].requests: missing field \"unordered\""
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": { "ordered": [] } })),
        "steps[0].requests: unknown field \"ordered\""
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": [{ "method": "a", "extra": 1 }] })),
        "steps[0].requests[0]: unknown field \"extra\""
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": ["", "b"] })),
        "steps[0].requests[0]: method must not be empty"
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": [{ "method": "a", "params": [] }] })),
        "steps[0].requests[0].params: expected object"
    );
    assert_eq!(
        step_error(json!({ "release": "run", "requests": [{ "method": "a", "denied": "no" }] })),
        "steps[0].requests[0].denied: expected boolean"
    );
}
