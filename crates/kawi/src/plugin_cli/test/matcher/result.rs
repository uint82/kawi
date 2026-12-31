use kawi_plugin::{HostPaths, PluginError};
use serde_json::Value;

use super::super::model::{ErrorSpec, ResultExpect};
use super::super::paths;

pub fn check_result(
    expect: &ResultExpect,
    actual: &Result<Value, PluginError>,
    paths: &HostPaths,
) -> Result<(), String> {
    match expect {
        ResultExpect::Ok(value) => {
            let expected = paths::resolve_value(value, paths);
            match actual {
                Ok(actual) if actual == &expected => Ok(()),
                Ok(actual) => Err(format!("expected ok {expected}, got ok {actual}")),
                Err(_error) => Err(format!(
                    "expected ok {expected}, got {}",
                    format_outcome(actual)
                )),
            }
        }
        ResultExpect::Error(spec) => match actual {
            Err(PluginError::Rpc(error)) if error_matches(spec, error, paths) => Ok(()),
            _ => Err(format!(
                "expected error {} ({}), got {}",
                spec.code,
                spec.label,
                format_outcome(actual)
            )),
        },
    }
}

fn error_matches(spec: &ErrorSpec, error: &kawi_plugin::RpcError, paths: &HostPaths) -> bool {
    if error.code != spec.code {
        return false;
    }
    if let Some(message) = spec.message.as_deref() {
        if error.message != message {
            return false;
        }
    }
    match spec.data.as_ref() {
        Some(data) => error.data.as_ref() == Some(&paths::resolve_value(data, paths)),
        None => true,
    }
}

fn format_outcome(actual: &Result<Value, PluginError>) -> String {
    match actual {
        Ok(value) => format!("ok {value}"),
        Err(PluginError::Rpc(error)) => format!(
            "error {} ({}) message {:?} data {}",
            error.code,
            error_name(error.code),
            error.message,
            error
                .data
                .as_ref()
                .map_or_else(|| "none".to_string(), Value::to_string)
        ),
        Err(error) => format!("harness failure: {error}"),
    }
}

fn error_name(code: i64) -> String {
    kawi_plugin::api_metadata::api_metadata()
        .error_types
        .iter()
        .find(|error| error.code == code)
        .map_or_else(|| format!("error {code}"), |error| error.name.to_string())
}
