use std::collections::{BTreeMap, BTreeSet, VecDeque};

use kawi_plugin::Capability;
use serde_json::{Map, Value};

use super::actions;
use super::model::{Case, ReplyOutcome, ScriptedReply, Step};
use super::syntax::{as_object, check_fields, nonempty_string, required, Metadata, ParseResult};

pub fn parse_case(value: &Value, default_name: &str) -> ParseResult<Case> {
    let object = as_object(value, "case")?;
    check_fields(object, &["name", "revoke", "replies", "steps"], "case")?;
    let metadata = Metadata::new();
    let name = case_name(object, default_name)?;
    let revoke = parse_revoke(object)?;
    let replies = parse_replies(object, &metadata)?;
    let steps = parse_steps(object, &metadata)?;
    Ok(Case {
        name,
        revoke,
        replies,
        steps,
    })
}

fn case_name(object: &Map<String, Value>, default_name: &str) -> ParseResult<String> {
    match object.get("name") {
        Some(value) => nonempty_string(value, "case.name"),
        None => Ok(default_name.to_string()),
    }
}

fn parse_revoke(object: &Map<String, Value>) -> ParseResult<Vec<Capability>> {
    let Some(value) = object.get("revoke") else {
        return Ok(Vec::new());
    };
    let names = value
        .as_array()
        .ok_or_else(|| "case.revoke: expected array".to_string())?;
    names
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let context = format!("case.revoke[{index}]");
            let name = nonempty_string(value, &context)?;
            Capability::parse(&name).ok_or_else(|| format!("{context}: unknown capability: {name}"))
        })
        .collect()
}

fn parse_replies(
    object: &Map<String, Value>,
    metadata: &Metadata,
) -> ParseResult<BTreeMap<String, VecDeque<ScriptedReply>>> {
    let Some(value) = object.get("replies") else {
        return Ok(BTreeMap::new());
    };
    let replies = value
        .as_object()
        .ok_or_else(|| "case.replies: expected object".to_string())?;
    let mut holds = BTreeSet::new();
    let mut queues = BTreeMap::new();
    for (method, list) in replies {
        let context = format!("case.replies[{method}]");
        let items = list
            .as_array()
            .ok_or_else(|| format!("{context}: expected array"))?;
        let mut queue = VecDeque::new();
        for (index, item) in items.iter().enumerate() {
            let reply = parse_reply(item, metadata, &format!("{context}[{index}]"))?;
            if let Some(name) = reply.hold.as_deref() {
                if !holds.insert(name.to_string()) {
                    return Err(format!("{context}[{index}]: duplicate hold \"{name}\""));
                }
            }
            queue.push_back(reply);
        }
        if !queue.is_empty() {
            queues.insert(method.clone(), queue);
        }
    }
    Ok(queues)
}

fn parse_reply(value: &Value, metadata: &Metadata, context: &str) -> ParseResult<ScriptedReply> {
    let object = as_object(value, context)?;
    check_fields(object, &["ok", "error", "hold"], context)?;
    let hold = object
        .get("hold")
        .map(|value| nonempty_string(value, &format!("{context}.hold")))
        .transpose()?;
    let has_ok = object.contains_key("ok");
    let has_error = object.contains_key("error");
    if has_ok == has_error {
        return Err(format!("{context}: must define exactly one of ok or error"));
    }
    let outcome = if has_ok {
        ReplyOutcome::Ok(required(object, "ok", context)?.clone())
    } else {
        ReplyOutcome::Error(metadata.error_spec(
            required(object, "error", context)?,
            &format!("{context}.error"),
        )?)
    };
    Ok(ScriptedReply { hold, outcome })
}

fn parse_steps(object: &Map<String, Value>, metadata: &Metadata) -> ParseResult<Vec<Step>> {
    let items = required(object, "steps", "case")?
        .as_array()
        .ok_or_else(|| "case.steps: expected array".to_string())?;
    items
        .iter()
        .enumerate()
        .map(|(index, item)| actions::parse_step(item, metadata, &format!("steps[{index}]")))
        .collect()
}
