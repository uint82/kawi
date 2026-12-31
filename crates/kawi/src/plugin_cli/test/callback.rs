use kawi_plugin::NotifyOutcome;
use serde_json::{Map, Value};

use super::model::{Action, Callback, ErrorSpec};
use super::syntax::{
    as_object, check_fields, required, string_field, u64_field, Metadata, ParseResult,
};

pub fn parse_event(
    value: &Value,
    step: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Action> {
    let (event, payload, expect_value, expect_context) = if let Some(event) = value.as_str() {
        let event = nonempty_event(event, context)?;
        (
            event,
            step.get("payload").cloned().unwrap_or(Value::Null),
            required(step, "expect", context)?,
            format!("{context}.expect"),
        )
    } else {
        let object = as_object(value, context)?;
        check_fields(object, &["event", "payload", "expect"], context)?;
        (
            string_field(object, "event", context)?,
            object.get("payload").cloned().unwrap_or(Value::Null),
            required(object, "expect", context)?,
            format!("{context}.expect"),
        )
    };
    validate_event(&event, metadata, &format!("{context}.event"))?;
    Ok(Action::Event {
        event,
        payload,
        expect: parse_notify_expect(expect_value, &expect_context)?,
    })
}

fn nonempty_event(event: &str, context: &str) -> ParseResult<String> {
    if event.is_empty() {
        return Err(format!("{context}: event must not be empty"));
    }
    Ok(event.to_string())
}

pub fn parse_callback(
    value: &Value,
    step: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Action> {
    let object = as_object(value, context)?;
    check_fields(
        object,
        &["autocmd", "timer", "process-job", "process_job", "expect"],
        context,
    )?;
    let callback = parse_callback_variant(object, metadata, context)?;
    let inline_expect = object.get("expect");
    let step_expect = step.get("expect");
    if inline_expect.is_some() && step_expect.is_some() {
        return Err(format!(
            "{context}: expect specified both inside callback and on step"
        ));
    }
    let expect_value = inline_expect
        .or(step_expect)
        .ok_or_else(|| format!("{context}: missing field \"expect\""))?;
    let expect = parse_notify_expect(expect_value, &format!("{context}.expect"))?;
    Ok(Action::Callback { callback, expect })
}

fn parse_callback_variant(
    object: &Map<String, Value>,
    metadata: &Metadata,
    context: &str,
) -> ParseResult<Callback> {
    let autocmd = object.get("autocmd");
    let timer = object.get("timer");
    if object.contains_key("process-job") && object.contains_key("process_job") {
        return Err(format!("{context}: duplicate process-job callback variant"));
    }
    let process_job = object
        .get("process-job")
        .or_else(|| object.get("process_job"));
    let variants = [autocmd.is_some(), timer.is_some(), process_job.is_some()];
    if variants.iter().filter(|present| **present).count() != 1 {
        return Err(format!("{context}: expected exactly one callback variant"));
    }
    if let Some(value) = autocmd {
        return parse_autocmd(value, metadata, &format!("{context}.autocmd"));
    }
    if let Some(value) = timer {
        return parse_timer(value, &format!("{context}.timer"));
    }
    let value = process_job.ok_or_else(|| format!("{context}: missing callback variant"))?;
    parse_process_job(value, &format!("{context}.process-job"))
}

fn parse_autocmd(value: &Value, metadata: &Metadata, context: &str) -> ParseResult<Callback> {
    let object = as_object(value, context)?;
    check_fields(object, &["registration", "event", "payload"], context)?;
    let registration = u64_field(object, "registration", context)?;
    let event = string_field(object, "event", context)?;
    validate_callback_event(&event, metadata, &format!("{context}.event"))?;
    let payload = object.get("payload").cloned().unwrap_or(Value::Null);
    Ok(Callback::Autocmd {
        registration,
        event,
        payload,
    })
}

fn parse_timer(value: &Value, context: &str) -> ParseResult<Callback> {
    let object = as_object(value, context)?;
    check_fields(object, &["timer", "payload"], context)?;
    let timer = u64_field(object, "timer", context)?;
    let payload = match object.get("payload") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return Err(format!("{context}.payload: expected string or null")),
    };
    Ok(Callback::Timer { timer, payload })
}

fn parse_process_job(value: &Value, context: &str) -> ParseResult<Callback> {
    let object = as_object(value, context)?;
    check_fields(object, &["job"], context)?;
    Ok(Callback::ProcessJob {
        job: u64_field(object, "job", context)?,
    })
}

fn validate_event(event: &str, metadata: &Metadata, context: &str) -> ParseResult<()> {
    if metadata.on_events.contains(event) {
        return Ok(());
    }
    if metadata.callback_events.contains(event) {
        return Err(format!(
            "{context}: {event} is callback-only and cannot be delivered via on_event"
        ));
    }
    Err(format!("{context}: unknown event: {event}"))
}

fn validate_callback_event(event: &str, metadata: &Metadata, context: &str) -> ParseResult<()> {
    if metadata.callback_events.contains(event) {
        return Ok(());
    }
    Err(format!("{context}: unknown event: {event}"))
}

pub fn parse_notify_expect(value: &Value, context: &str) -> ParseResult<NotifyOutcome> {
    let text = value
        .as_str()
        .ok_or_else(|| format!("{context}: expected delivery outcome string"))?;
    match text.to_ascii_lowercase().as_str() {
        "queued" => Ok(NotifyOutcome::Queued),
        "notrunning" | "not_running" => Ok(NotifyOutcome::NotRunning),
        "notsubscribed" | "not_subscribed" => Ok(NotifyOutcome::NotSubscribed),
        "denied" => Ok(NotifyOutcome::Denied),
        "overflow" => Ok(NotifyOutcome::Overflow),
        _ => Err(format!(
            "{context}: unknown delivery outcome: {text} (expected Queued, NotRunning, NotSubscribed, Denied, or Overflow)"
        )),
    }
}

pub fn error_spec(metadata: &Metadata, value: &Value, context: &str) -> ParseResult<ErrorSpec> {
    metadata.error_spec(value, context)
}
