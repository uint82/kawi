use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use serde_json::Value;

use crate::capability::{host_method_capability, is_host_method_allowed, CapabilityRegistry};
use crate::host::{PluginHost, PluginHostEvent};
use crate::protocol::{RpcError, INTERNAL_ERROR};

use super::jobs::{opened_job, PollDecision};
use super::state::{complete_pending, CoreShared};

const DRIVER_POLL: std::time::Duration = std::time::Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPaths {
    pub plugin_dir: PathBuf,
    pub workspace: PathBuf,
    pub config: PathBuf,
    pub home: PathBuf,
    pub plugin_data: PathBuf,
}

pub trait HostResponder: Send + 'static {
    fn reply(&mut self, method: &str, params: &Value) -> Option<ScriptReply>;

    fn configure(&mut self, _paths: &HostPaths) {}
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptReply {
    Respond(Result<Value, RpcError>),
    Hold,
    HoldResult(Result<Value, RpcError>),
    HoldNamed {
        name: String,
        result: Result<Value, RpcError>,
    },
}

pub(crate) struct Driver {
    pub(crate) host: Arc<PluginHost>,
    pub(crate) plugin: String,
    pub(crate) registry: CapabilityRegistry,
    pub(crate) shared: Arc<CoreShared>,
    pub(crate) responder: Option<Box<dyn HostResponder>>,
}

impl Driver {
    pub(crate) fn run(mut self, events: Receiver<PluginHostEvent>, stop: Arc<AtomicBool>) {
        while !stop.load(Ordering::SeqCst) {
            let event = match events.recv_timeout(DRIVER_POLL) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            self.handle(event);
        }
    }

    fn handle(&mut self, event: PluginHostEvent) {
        match event {
            PluginHostEvent::HostRequest {
                plugin,
                id,
                method,
                params,
            } => self.handle_host_request(&plugin, id, method, params),
            PluginHostEvent::InvocationFinished {
                request, result, ..
            } => {
                self.shared.lock().finished.insert(request, result);
                self.shared.notify();
            }
            PluginHostEvent::Log { line, .. } => {
                self.shared.lock().logs.push(line);
                self.shared.notify();
            }
            PluginHostEvent::StatusChanged { status, .. } => {
                self.shared.lock().statuses.push(status);
                self.shared.notify();
            }
            PluginHostEvent::CapabilityRequired { capability, .. } => {
                self.shared.lock().required.push(capability);
                self.shared.notify();
            }
            PluginHostEvent::JobEvent { .. } | PluginHostEvent::JobReady { .. } => {}
            PluginHostEvent::Flush(done) => {
                let _ = done.try_send(());
            }
        }
    }

    fn handle_host_request(&mut self, plugin: &str, id: Value, method: String, params: Value) {
        if id.is_null() {
            self.handle_notification(&method, &params);
            return;
        }
        let automatic = is_automatic(&method);
        if !is_host_method_allowed(&self.registry, plugin, &method) {
            let index = self
                .shared
                .lock()
                .record(&method, &params, true, automatic, false);
            self.reply_now(index, id, &method, Err(capability_denied(&method)));
            return;
        }
        match method.as_str() {
            "process.poll" => self.handle_poll(plugin, id, &method, params),
            "process.status" => self.handle_status(id, &method, params),
            "process.kill" if self.handle_kill_if_running(id.clone(), &method, &params) => {}
            _ => self.handle_responded(plugin, id, &method, params, automatic),
        }
    }

    fn handle_notification(&mut self, method: &str, params: &Value) {
        let mut state = self.shared.lock();
        state.record(method, params, false, is_automatic(method), false);
        if method == "process.cancel" {
            if let Some(job) = job_id(params) {
                for poll_index in state.jobs.cancel(job) {
                    state.drop_pending_index(poll_index);
                }
            }
        }
    }

    fn handle_poll(&mut self, plugin: &str, id: Value, method: &str, params: Value) {
        let decision = {
            let mut state = self.shared.lock();
            let index = state.record(method, &params, false, true, false);
            match job_id(&params) {
                Some(job) => match state.jobs.poll(job) {
                    PollDecision::Reply(result) => (index, PollOutcome::Reply(result)),
                    PollDecision::Hold if state.jobs.hold_poll(job, index) => {
                        state.add_pending(index, id.clone(), method, None, None);
                        (index, PollOutcome::Hold)
                    }
                    PollDecision::Hold => (index, PollOutcome::Reply(Err(invalid_job()))),
                },
                None => (index, PollOutcome::Reply(Err(invalid_job()))),
            }
        };
        match decision {
            (index, PollOutcome::Reply(result)) => self.reply_now(index, id, method, result),
            (_, PollOutcome::Hold) => {
                self.host.hold_host_request(plugin, &id);
            }
        }
    }

    fn handle_status(&mut self, id: Value, method: &str, params: Value) {
        let (index, result) = {
            let mut state = self.shared.lock();
            let index = state.record(method, &params, false, true, false);
            let result = match job_id(&params) {
                Some(job) => state.jobs.status(job),
                None => Err(invalid_job()),
            };
            (index, result)
        };
        self.reply_now(index, id, method, result);
    }

    fn handle_kill_if_running(&mut self, id: Value, method: &str, params: &Value) -> bool {
        let Some(job) = job_id(params) else {
            return false;
        };
        let (index, pending) = {
            let mut state = self.shared.lock();
            if !state.jobs.is_running(job) {
                return false;
            }
            let index = state.record(method, params, false, false, false);
            let pending = state.jobs.kill(job).and_then(|(poll_index, batch)| {
                let mut completion = state.take_pending_index(poll_index)?;
                completion.result = Ok(Value::Array(batch));
                Some(completion)
            });
            (index, pending)
        };
        self.reply_now(index, id, method, Ok(Value::Null));
        if let Some(completion) = pending {
            complete_pending(&self.host, &self.plugin, &self.shared, completion);
        }
        true
    }

    fn handle_responded(
        &mut self,
        plugin: &str,
        id: Value,
        method: &str,
        params: Value,
        automatic: bool,
    ) {
        let reply = match self.responder.as_mut() {
            Some(responder) => responder.reply(method, &params),
            None => None,
        };
        match reply {
            Some(ScriptReply::Respond(result)) => {
                let index = self
                    .shared
                    .lock()
                    .record(method, &params, false, automatic, false);
                self.reply_now(index, id, method, result);
            }
            Some(ScriptReply::Hold) => {
                let index = self
                    .shared
                    .lock()
                    .record(method, &params, false, automatic, false);
                self.defer(index, plugin, id, method, None, None);
            }
            Some(ScriptReply::HoldResult(result)) => {
                let index = self
                    .shared
                    .lock()
                    .record(method, &params, false, automatic, false);
                self.defer(index, plugin, id, method, None, Some(result));
            }
            Some(ScriptReply::HoldNamed { name, result }) => {
                let index = self
                    .shared
                    .lock()
                    .record(method, &params, false, automatic, false);
                self.defer(index, plugin, id, method, Some(name), Some(result));
            }
            None => {
                let index = self
                    .shared
                    .lock()
                    .record(method, &params, false, automatic, true);
                let error =
                    RpcError::new(INTERNAL_ERROR, format!("unexpected host request: {method}"));
                self.reply_now(index, id, method, Err(error));
            }
        }
    }

    fn defer(
        &self,
        index: usize,
        plugin: &str,
        id: Value,
        method: &str,
        name: Option<String>,
        result: Option<Result<Value, RpcError>>,
    ) {
        self.shared
            .lock()
            .add_pending(index, id.clone(), method, name, result);
        self.host.hold_host_request(plugin, &id);
    }

    fn reply_now(&self, index: usize, id: Value, method: &str, result: Result<Value, RpcError>) {
        self.register_opened_job(method, &result);
        let failed = result.is_err();
        let _ = self.host.respond(&self.plugin, id, result);
        self.shared.finish_record(index, failed);
    }

    fn register_opened_job(&self, method: &str, result: &Result<Value, RpcError>) {
        let Some(job) = opened_job(method, result) else {
            return;
        };
        self.shared.lock().jobs.open(job);
    }
}

enum PollOutcome {
    Reply(Result<Value, RpcError>),
    Hold,
}

fn is_automatic(method: &str) -> bool {
    matches!(method, "process.poll" | "process.status" | "process.cancel")
}

fn job_id(params: &Value) -> Option<u64> {
    params.get("job").and_then(Value::as_u64)
}

fn invalid_job() -> RpcError {
    RpcError::invalid_params("process job is required")
}

fn capability_denied(method: &str) -> RpcError {
    match host_method_capability(method) {
        crate::capability::MethodCapability::Required(capability) => {
            RpcError::capability_denied(capability.name(), None)
        }
        _ => RpcError::capability_denied("unknown", None),
    }
}
