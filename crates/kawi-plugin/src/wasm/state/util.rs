use super::super::bindings::kawi::plugin::types::Error;
use super::super::output::OutputSink;
use super::super::output::OUTPUT_LIMIT;
use super::HostBridge;
use crate::protocol::{RpcError, PLUGIN_UNAVAILABLE};

pub(crate) fn decode_json<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
) -> Result<T, Error> {
    serde_json::from_value(value).map_err(|error| {
        super::super::convert::error_from_rpc(RpcError::new(PLUGIN_UNAVAILABLE, error.to_string()))
    })
}

pub(crate) fn serialize_params<T: serde::Serialize>(params: T) -> Result<serde_json::Value, Error> {
    serde_json::to_value(params).map_err(|error| {
        super::super::convert::error_from_rpc(RpcError::new(PLUGIN_UNAVAILABLE, error.to_string()))
    })
}

pub(super) fn drain_output(sink: &OutputSink, stream: &str, bridge: &HostBridge) {
    let drained = sink.take();
    for line in drained.text.lines() {
        bridge.log(format!("{stream}: {line}"));
    }
    if drained.truncated {
        bridge.log(format!(
            "{stream}: output truncated after {OUTPUT_LIMIT} bytes"
        ));
    }
}
