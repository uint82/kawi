use std::sync::{Arc, Mutex};

use serde_json::Value;

use kawi_plugin::{HostResponder, RpcError, ScriptReply};

use super::editor::{apply_edit, diagnostics_invalid, oversized_state_value, state_value};
use super::model::{HostPolicy, Policy};

pub(crate) struct ConformanceResponder {
    pub(crate) policy: Arc<Mutex<Policy>>,
}

impl HostResponder for ConformanceResponder {
    fn reply(&mut self, method: &str, params: &Value) -> Option<ScriptReply> {
        let mut policy = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(script) = policy.surround.as_mut() {
            if let Some(result) = script.reply(method, params) {
                return Some(ScriptReply::Respond(result));
            }
        }
        if let Some(script) = policy.fuzzy.as_mut() {
            if let Some(reply) = script.reply(method, params) {
                return Some(reply);
            }
        }
        let host_policy = policy.take_host_policy(method);
        drop(policy);
        let result = host_result(method, params, &host_policy);
        if host_policy.withhold || host_policy.withhold_method.as_deref() == Some(method) {
            Some(ScriptReply::HoldResult(result))
        } else {
            Some(ScriptReply::Respond(result))
        }
    }
}

fn host_result(method: &str, params: &Value, policy: &HostPolicy) -> Result<Value, RpcError> {
    match method {
        "editor.get_state" if policy.oversize_response => Ok(oversized_state_value()),
        "editor.get_state" => Ok(state_value(
            policy.state_buffer,
            policy.state_text.as_deref(),
        )),
        "editor.apply_edit" if policy.invalid_position => {
            Err(RpcError::invalid_position("edit position is out of range"))
        }
        "editor.apply_edit" if policy.stale_revision => Err(RpcError::stale_revision(
            params
                .get("revision")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            7,
        )),
        "editor.apply_edit" => apply_edit(params, policy.state_text.as_deref()),
        "editor.set_diagnostics" => match diagnostics_invalid(params) {
            Some(error) => Err(error),
            None => Ok(Value::Null),
        },
        "ui.message" => Ok(Value::Null),
        _ => Ok(Value::Null),
    }
}
