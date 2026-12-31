use serde_json::{Map, Value};

use super::model::{RequestAssertion, RequestPattern};
use super::syntax::{as_object, bool_field, check_fields, required, string_field, ParseResult};

pub fn parse_assertion(value: &Value, context: &str) -> ParseResult<RequestAssertion> {
    if let Some(items) = value.as_array() {
        return Ok(RequestAssertion::Ordered(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| parse_pattern(item, &format!("{context}[{index}]")))
                .collect::<ParseResult<Vec<_>>>()?,
        ));
    }
    let object = as_object(value, context)?;
    check_fields(object, &["unordered"], context)?;
    let items = required(object, "unordered", context)?
        .as_array()
        .ok_or_else(|| format!("{context}.unordered: expected array"))?;
    let patterns = items
        .iter()
        .enumerate()
        .map(|(index, item)| parse_pattern(item, &format!("{context}.unordered[{index}]")))
        .collect::<ParseResult<Vec<_>>>()?;
    Ok(RequestAssertion::Unordered(patterns))
}

fn parse_pattern(value: &Value, context: &str) -> ParseResult<RequestPattern> {
    if let Some(method) = value.as_str() {
        if method.is_empty() {
            return Err(format!("{context}: method must not be empty"));
        }
        return Ok(RequestPattern {
            method: method.to_string(),
            params: None,
            denied: None,
        });
    }
    let object = as_object(value, context)?;
    check_fields(object, &["method", "params", "denied"], context)?;
    let method = string_field(object, "method", context)?;
    let params = parse_params(object, context)?;
    let denied = object
        .get("denied")
        .map(|_| bool_field(object, "denied", context))
        .transpose()?;
    Ok(RequestPattern {
        method,
        params,
        denied,
    })
}

fn parse_params(
    object: &Map<String, Value>,
    context: &str,
) -> ParseResult<Option<Map<String, Value>>> {
    let Some(value) = object.get("params") else {
        return Ok(None);
    };
    let params = value
        .as_object()
        .ok_or_else(|| format!("{context}.params: expected object"))?;
    Ok(Some(params.clone()))
}
