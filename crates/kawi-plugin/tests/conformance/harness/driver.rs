use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde_json::Value;

use kawi_plugin::{
    host_method_capability, is_host_method_allowed, CapabilityRegistry, MethodCapability,
    PluginHost, PluginHostEvent, PluginStatus, RpcError,
};

use super::editor::{apply_edit, diagnostics_invalid, oversized_state_value, state_value};
use super::model::{
    DeferredResponse, Finished, HostPolicy, HostRequestRecord, Observation, Policy,
};
use super::DRIVER_POLL;

pub(crate) struct Driver {
    pub(crate) host: Arc<PluginHost>,
    pub(crate) registry: CapabilityRegistry,
    pub(crate) observation: Arc<Mutex<Observation>>,
    pub(crate) policy: Arc<Mutex<Policy>>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) finished: Sender<Finished>,
}

impl Driver {
    pub(crate) fn spawn(self, events: Receiver<PluginHostEvent>) -> JoinHandle<()> {
        thread::Builder::new()
            .name("kawi-conformance-driver".to_string())
            .spawn(move || self.run(events))
            .expect("spawn conformance driver")
    }

    fn run(self, events: Receiver<PluginHostEvent>) {
        while !self.stop.load(Ordering::SeqCst) {
            let event = match events.recv_timeout(DRIVER_POLL) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            self.handle(event);
        }
    }

    fn handle(&self, event: PluginHostEvent) {
        match event {
            PluginHostEvent::HostRequest {
                plugin,
                id,
                method,
                params,
            } => self.handle_host_request(&plugin, id, &method, params),
            PluginHostEvent::InvocationFinished {
                request, result, ..
            } => {
                let _ = self.finished.send(Finished { request, result });
            }
            PluginHostEvent::Log { line, .. } => self.observe_log(line),
            PluginHostEvent::StatusChanged { status, .. } => self.observe_status(status),
            PluginHostEvent::CapabilityRequired { capability, .. } => {
                self.observation
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .required
                    .push(capability);
            }
            PluginHostEvent::JobEvent { .. } | PluginHostEvent::JobReady { .. } => {}
        }
    }

    fn handle_host_request(&self, plugin: &str, id: Value, method: &str, params: Value) {
        if id.is_null() {
            self.record_host_request(method, &params, false);
            return;
        }
        let allowed =
            method == "process.poll" || is_host_method_allowed(&self.registry, plugin, method);
        let index = self.record_host_request(method, &params, !allowed);
        if !allowed {
            let _ = self
                .host
                .respond(plugin, id, Err(capability_denied(method)));
            self.mark_responded(index);
            return;
        }
        if self.surround_reply(plugin, id.clone(), method, &params, index) {
            return;
        }
        if self.fuzzy_reply(plugin, id.clone(), method, &params, index) {
            return;
        }
        let policy = self.take_host_policy(method);
        let result = host_result(method, &params, &policy);
        if policy.withhold || policy.withhold_method.as_deref() == Some(method) {
            self.defer_response(plugin, id, result, index);
            return;
        }
        if method == "editor.apply_edit" && result.is_ok() {
            self.observation
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .applied_edits += 1;
        }
        let _ = self.host.respond(plugin, id, result);
        self.mark_responded(index);
    }

    fn record_host_request(&self, method: &str, params: &Value, denied: bool) -> usize {
        let mut observation = self
            .observation
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        observation.host_requests.push(HostRequestRecord {
            method: method.to_string(),
            params: params.clone(),
            denied,
            deferred: false,
            responded: false,
        });
        observation.host_requests.len() - 1
    }

    pub(crate) fn mark_deferred(&self, index: usize) {
        if let Some(request) = self
            .observation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .host_requests
            .get_mut(index)
        {
            request.deferred = true;
        }
    }

    pub(crate) fn mark_responded(&self, index: usize) {
        if let Some(request) = self
            .observation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .host_requests
            .get_mut(index)
        {
            request.responded = true;
        }
    }

    fn take_host_policy(&self, method: &str) -> HostPolicy {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take_host_policy(method)
    }

    fn defer_response(
        &self,
        plugin: &str,
        id: Value,
        result: Result<Value, RpcError>,
        index: usize,
    ) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .deferred
            .push(DeferredResponse {
                plugin: plugin.to_string(),
                id,
                result,
                index,
            });
        self.mark_deferred(index);
    }

    fn observe_log(&self, line: String) {
        self.observation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .logs
            .push(line);
    }

    fn observe_status(&self, status: PluginStatus) {
        self.observation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .statuses
            .push(status);
    }
}

fn capability_denied(method: &str) -> RpcError {
    match host_method_capability(method) {
        MethodCapability::Required(capability) => {
            RpcError::capability_denied(capability.name(), None)
        }
        _ => RpcError::capability_denied("unknown", None),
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
