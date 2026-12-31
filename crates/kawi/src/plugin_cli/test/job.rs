use kawi_plugin::{JobExitedEvent, JobOutputEvent, JobState, JobStream, ProcessJobEvent};
use serde_json::{Map, Value};

use super::model::Action;
use super::syntax::{
    as_object, bool_field, check_fields, required, string_field, u64_field, u64_value, ParseResult,
};

pub fn parse_job(value: &Value, step: &Map<String, Value>, context: &str) -> ParseResult<Action> {
    if value.as_u64().is_some() {
        let job = u64_value(value, context)?;
        let output = step.get("output");
        let exit = step.get("exit");
        let event = parse_event(job, output, exit, context)?;
        return Ok(Action::Job { job, event });
    }
    let object = as_object(value, context)?;
    check_fields(object, &["job", "output", "exit"], context)?;
    let job = u64_field(object, "job", context)?;
    let event = parse_event(job, object.get("output"), object.get("exit"), context)?;
    Ok(Action::Job { job, event })
}

fn parse_event(
    job: u64,
    output: Option<&Value>,
    exit: Option<&Value>,
    context: &str,
) -> ParseResult<ProcessJobEvent> {
    if output.is_some() == exit.is_some() {
        return Err(format!("{context}: expected exactly one of output or exit"));
    }
    if let Some(value) = output {
        let mut event = parse_output(value, &format!("{context}.output"))?;
        event.job = job;
        return Ok(ProcessJobEvent::Output(event));
    }
    let value = exit.ok_or_else(|| format!("{context}: missing output or exit"))?;
    let mut event = parse_exit(value, &format!("{context}.exit"))?;
    event.job = job;
    Ok(ProcessJobEvent::Exited(event))
}

fn parse_output(value: &Value, context: &str) -> ParseResult<JobOutputEvent> {
    let object = as_object(value, context)?;
    check_fields(object, &["stream", "data", "truncated"], context)?;
    let stream = match string_field(object, "stream", context)?.as_str() {
        "stdout" => JobStream::Stdout,
        "stderr" => JobStream::Stderr,
        other => return Err(format!("{context}.stream: unknown stream: {other}")),
    };
    let data = required(object, "data", context)?
        .as_str()
        .ok_or_else(|| format!("{context}.data: expected string"))?
        .to_string();
    let truncated = bool_field(object, "truncated", context)?;
    Ok(JobOutputEvent {
        job: 0,
        stream,
        data,
        truncated,
    })
}

fn parse_exit(value: &Value, context: &str) -> ParseResult<JobExitedEvent> {
    let object = as_object(value, context)?;
    check_fields(object, &["state", "exit_code", "signal"], context)?;
    let state = match string_field(object, "state", context)?.as_str() {
        "exited" => JobState::Exited,
        "killed" => JobState::Killed,
        "failed" => JobState::Failed,
        "running" => {
            return Err(format!(
                "{context}.state: running is not a terminal job state"
            ))
        }
        other => return Err(format!("{context}.state: unknown job state: {other}")),
    };
    Ok(JobExitedEvent {
        job: 0,
        state,
        exit_code: optional_i32(object, "exit_code", context)?,
        signal: optional_i32(object, "signal", context)?,
    })
}

fn optional_i32(object: &Map<String, Value>, key: &str, context: &str) -> ParseResult<Option<i32>> {
    let value = required(object, key, context)?;
    if value.is_null() {
        return Ok(None);
    }
    let number = value
        .as_i64()
        .ok_or_else(|| format!("{context}.{key}: expected integer or null"))?;
    i32::try_from(number)
        .map(Some)
        .map_err(|_| format!("{context}.{key}: integer out of range"))
}
