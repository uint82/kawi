use serde_json::{Map, Value};

use super::callback;
use super::job;
use super::model::{Action, ErrorSpec, RequestAssertion, ResultExpect, Step};
use super::requests;
use super::syntax::{
    as_object, check_fields, nonempty_string, required, string_field, Metadata, ParseResult,
};

const ACTIONS: &[&str] = &[
    "start", "finish", "invoke", "release", "job", "event", "callback",
];

pub fn parse_step(value: &Value, metadata: &Metadata, context: &str) -> ParseResult<Step> {
    let object = as_object(value, context)?;
    let (action_name, action_value) = find_action(object, context)?;
    let allowed = allowed_fields(action_name, action_value);
    check_fields(object, &allowed, context)?;
    let action_context = format!("{context}.{action_name}");
    let action = parse_action(action_name, action_value, object, metadata, &action_context)?;
    let requests = parse_requests(object, context)?;
    Ok(Step { action, requests })
}

fn find_action<'a>(
    object: &'a Map<String, Value>,
    context: &str,
) -> ParseResult<(&'static str, &'a Value)> {
    let present = ACTIONS
        .iter()
        .filter_map(|name| object.get(*name).map(|value| (*name, value)))
        .collect::<Vec<_>>();
    if present.len() != 1 {
        return Err(format!("{context}: expected exactly one action"));
    }
    present
        .first()
        .copied()
        .ok_or_else(|| format!("{context}: missing action"))
}

fn allowed_fields<'a>(action: &'a str, value: &Value) -> Vec<&'a str> {
    let mut fields = vec![action, "requests"];
    match action {
        "start" if value.is_string() => {
            fields.extend(["handle", "args"]);
        }
        "finish" if value.is_string() => fields.push("expect"),
        "invoke" if value.is_string() => fields.extend(["args", "expect"]),
        "job" if value.as_u64().is_some() => fields.extend(["output", "exit"]),
        "event" if value.is_string() => fields.extend(["payload", "expect"]),
        "callback" => fields.push("expect"),
        _ => {}
    }
    fields
}

fn parse_requests(
    object: &Map<String, Value>,
    context: &str,
) -> ParseResult<Option<RequestAssertion>> {
    let Some(value) = object.get("requests") else {
        return Ok(None);
    };
    requests::parse_assertion(value, &format!("{context}.requests")).map(Some)
}

fn parse_action(
    name: &str,
    value: &Value,
    step: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Action> {
    match name {
        "start" => parse_start(value, step, context),
        "finish" => parse_finish(value, step, metadata, context),
        "invoke" => parse_invoke(value, step, metadata, context),
        "release" => Ok(Action::Release(nonempty_string(value, context)?)),
        "job" => job::parse_job(value, step, context),
        "event" => callback::parse_event(value, step, metadata, context),
        "callback" => callback::parse_callback(value, step, metadata, context),
        _ => Err(format!("{context}: unknown action")),
    }
}

fn parse_start(value: &Value, step: &Map<String, Value>, context: &str) -> ParseResult<Action> {
    if value.is_string() {
        let command = nonempty_string(value, context)?;
        let handle = string_field(step, "handle", context)?;
        let args = step.get("args").cloned().unwrap_or(Value::Null);
        return Ok(Action::Start {
            command,
            handle,
            args,
        });
    }
    let object = as_object(value, context)?;
    check_fields(object, &["command", "handle", "args"], context)?;
    Ok(Action::Start {
        command: string_field(object, "command", context)?,
        handle: string_field(object, "handle", context)?,
        args: object.get("args").cloned().unwrap_or(Value::Null),
    })
}

fn parse_finish(
    value: &Value,
    step: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Action> {
    if value.is_string() {
        let handle = nonempty_string(value, context)?;
        let expect_value = required(step, "expect", context)?;
        let expect = parse_result_expect(expect_value, metadata, &format!("{context}.expect"))?;
        return Ok(Action::Finish { handle, expect });
    }
    let object = as_object(value, context)?;
    check_fields(object, &["handle", "expect"], context)?;
    Ok(Action::Finish {
        handle: string_field(object, "handle", context)?,
        expect: parse_result_expect(
            required(object, "expect", context)?,
            metadata,
            &format!("{context}.expect"),
        )?,
    })
}

fn parse_invoke(
    value: &Value,
    step: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Action> {
    if value.is_string() {
        let command = nonempty_string(value, context)?;
        let args = step.get("args").cloned().unwrap_or(Value::Null);
        let expect_value = required(step, "expect", context)?;
        let expect = parse_result_expect(expect_value, metadata, &format!("{context}.expect"))?;
        return Ok(Action::Invoke {
            command,
            args,
            expect,
        });
    }
    let object = as_object(value, context)?;
    check_fields(object, &["command", "args", "expect"], context)?;
    Ok(Action::Invoke {
        command: string_field(object, "command", context)?,
        args: object.get("args").cloned().unwrap_or(Value::Null),
        expect: parse_result_expect(
            required(object, "expect", context)?,
            metadata,
            &format!("{context}.expect"),
        )?,
    })
}

fn parse_result_expect(
    value: &Value,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<ResultExpect> {
    let object = as_object(value, context)?;
    check_fields(object, &["ok", "error"], context)?;
    let has_ok = object.contains_key("ok");
    let has_error = object.contains_key("error");
    if has_ok == has_error {
        return Err(format!("{context}: expected exactly one of ok or error"));
    }
    if has_ok {
        return Ok(ResultExpect::Ok(required(object, "ok", context)?.clone()));
    }
    let spec: ErrorSpec = callback::error_spec(
        metadata,
        required(object, "error", context)?,
        &format!("{context}.error"),
    )?;
    Ok(ResultExpect::Error(spec))
}
