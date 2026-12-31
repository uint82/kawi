use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::model::ErrorSpec;

pub type ParseResult<T> = Result<T, String>;

const CALLBACK_ONLY_EVENTS: &[&str] = &[
    "window_created",
    "window_closed",
    "language_changed",
    "user",
];

pub struct Metadata {
    errors_by_name: BTreeMap<String, i64>,
    names_by_code: BTreeMap<i64, String>,
    descriptions: BTreeMap<i64, String>,
    pub on_events: BTreeSet<String>,
    pub callback_events: BTreeSet<String>,
}

impl Metadata {
    pub fn new() -> Self {
        let metadata = kawi_plugin::api_metadata::api_metadata();
        let errors_by_name = metadata
            .error_types
            .iter()
            .map(|error| (error.name.to_string(), error.code))
            .collect();
        let names_by_code = metadata
            .error_types
            .iter()
            .map(|error| (error.code, error.name.to_string()))
            .collect();
        let descriptions = metadata
            .error_types
            .iter()
            .map(|error| (error.code, error.description.to_string()))
            .collect();
        let callback_events: BTreeSet<String> = metadata
            .events
            .iter()
            .map(|event| event.name.to_string())
            .collect();
        let mut on_events = callback_events.clone();
        for name in CALLBACK_ONLY_EVENTS {
            on_events.remove(*name);
        }
        Self {
            errors_by_name,
            names_by_code,
            descriptions,
            on_events,
            callback_events,
        }
    }

    pub fn error_spec(&self, value: &Value, context: &str) -> ParseResult<ErrorSpec> {
        match value {
            Value::String(name) => self.named_error(name, context),
            Value::Number(number) if number.as_i64().is_some() => {
                Ok(self.numeric_error(number.as_i64().unwrap_or_default()))
            }
            Value::Object(object) => self.object_error(object, context),
            _ => Err(format!(
                "{context}: expected error code name, number, or object"
            )),
        }
    }

    fn named_error(&self, name: &str, context: &str) -> ParseResult<ErrorSpec> {
        let code = self
            .errors_by_name
            .get(name)
            .copied()
            .ok_or_else(|| format!("{context}: unknown error code: {name}"))?;
        Ok(ErrorSpec {
            code,
            label: name.to_string(),
            message: None,
            default_message: self.description(code),
            data: None,
        })
    }

    fn numeric_error(&self, code: i64) -> ErrorSpec {
        ErrorSpec {
            code,
            label: self
                .names_by_code
                .get(&code)
                .cloned()
                .unwrap_or_else(|| format!("error {code}")),
            message: None,
            default_message: self.description(code),
            data: None,
        }
    }

    fn object_error(&self, object: &Map<String, Value>, context: &str) -> ParseResult<ErrorSpec> {
        check_fields(object, &["code", "message", "data"], context)?;
        let code_value = required(object, "code", context)?;
        let code = match code_value {
            Value::String(name) => self
                .errors_by_name
                .get(name)
                .copied()
                .ok_or_else(|| format!("{context}: unknown error code: {name}"))?,
            Value::Number(number) if number.as_i64().is_some() => {
                number.as_i64().unwrap_or_default()
            }
            _ => return Err(format!("{context}: expected error code name or number")),
        };
        let mut spec = self.numeric_error(code);
        if let Some(message) = object.get("message") {
            let message = message
                .as_str()
                .ok_or_else(|| format!("{context}: message must be a string"))?;
            spec.message = Some(message.to_string());
        }
        spec.data = object.get("data").cloned();
        Ok(spec)
    }

    fn description(&self, code: i64) -> String {
        self.descriptions
            .get(&code)
            .cloned()
            .unwrap_or_else(|| format!("error {code}"))
    }
}

pub fn as_object<'a>(value: &'a Value, context: &str) -> ParseResult<&'a Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| format!("{context}: expected object"))
}

pub fn check_fields(
    object: &Map<String, Value>,
    allowed: &[&str],
    context: &str,
) -> ParseResult<()> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("{context}: unknown field \"{key}\""));
    }
    Ok(())
}

pub fn required<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    context: &str,
) -> ParseResult<&'a Value> {
    object
        .get(key)
        .ok_or_else(|| format!("{context}: missing field \"{key}\""))
}

pub fn nonempty_string(value: &Value, context: &str) -> ParseResult<String> {
    let text = value
        .as_str()
        .ok_or_else(|| format!("{context}: expected string"))?;
    if text.is_empty() {
        return Err(format!("{context}: must not be empty"));
    }
    Ok(text.to_string())
}

pub fn string_field(object: &Map<String, Value>, key: &str, context: &str) -> ParseResult<String> {
    nonempty_string(required(object, key, context)?, &format!("{context}.{key}"))
}

pub fn u64_value(value: &Value, context: &str) -> ParseResult<u64> {
    value
        .as_u64()
        .ok_or_else(|| format!("{context}: expected non-negative integer"))
}

pub fn u64_field(object: &Map<String, Value>, key: &str, context: &str) -> ParseResult<u64> {
    u64_value(required(object, key, context)?, &format!("{context}.{key}"))
}

pub fn bool_field(object: &Map<String, Value>, key: &str, context: &str) -> ParseResult<bool> {
    required(object, key, context)?
        .as_bool()
        .ok_or_else(|| format!("{context}.{key}: expected boolean"))
}
