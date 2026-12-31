use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::capability::Capability;
use crate::error::PluginError;
use crate::host::{PluginHost, PluginStatus};
use crate::protocol::RpcError;

use super::jobs::{opened_job, ScriptedJobs};

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestRecord {
    pub method: String,
    pub params: Value,
    pub denied: bool,
    pub deferred: bool,
    pub responded: bool,
    pub automatic: bool,
    pub failed: bool,
    pub unexpected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HostObservation {
    pub host_requests: Vec<HostRequestRecord>,
    pub logs: Vec<String>,
    pub statuses: Vec<PluginStatus>,
    pub required: Vec<Capability>,
}

pub(crate) struct PendingReply {
    pub(crate) index: usize,
    pub(crate) id: Value,
    pub(crate) method: String,
    pub(crate) name: Option<String>,
    pub(crate) result: Option<Result<Value, RpcError>>,
}

pub(crate) struct PendingCompletion {
    pub(crate) index: usize,
    pub(crate) id: Value,
    pub(crate) method: String,
    pub(crate) result: Result<Value, RpcError>,
}

#[derive(Default)]
pub(crate) struct CoreState {
    pub(crate) requests: Vec<HostRequestRecord>,
    pub(crate) logs: Vec<String>,
    pub(crate) statuses: Vec<PluginStatus>,
    pub(crate) required: Vec<Capability>,
    pub(crate) pending: Vec<PendingReply>,
    pub(crate) finished: HashMap<u64, Result<Value, PluginError>>,
    pub(crate) jobs: ScriptedJobs,
}

impl CoreState {
    pub(crate) fn record(
        &mut self,
        method: &str,
        params: &Value,
        denied: bool,
        automatic: bool,
        unexpected: bool,
    ) -> usize {
        self.requests.push(HostRequestRecord {
            method: method.to_string(),
            params: params.clone(),
            denied,
            deferred: false,
            responded: false,
            automatic,
            failed: false,
            unexpected,
        });
        self.requests.len() - 1
    }

    pub(crate) fn finish_record(&mut self, index: usize, failed: bool) {
        if let Some(request) = self.requests.get_mut(index) {
            request.responded = true;
            request.failed = failed;
        }
    }

    pub(crate) fn add_pending(
        &mut self,
        index: usize,
        id: Value,
        method: &str,
        name: Option<String>,
        result: Option<Result<Value, RpcError>>,
    ) {
        if let Some(request) = self.requests.get_mut(index) {
            request.deferred = true;
        }
        self.pending.push(PendingReply {
            index,
            id,
            method: method.to_string(),
            name,
            result,
        });
    }

    pub(crate) fn remove_pending(&mut self, position: usize) -> PendingReply {
        self.pending.remove(position)
    }

    pub(crate) fn drop_pending_index(&mut self, index: usize) {
        if let Some(position) = self.pending.iter().position(|entry| entry.index == index) {
            self.pending.remove(position);
        }
    }

    pub(crate) fn take_pending_index(&mut self, index: usize) -> Option<PendingCompletion> {
        let position = self.pending.iter().position(|entry| entry.index == index)?;
        let entry = self.pending.remove(position);
        let result = entry.result.unwrap_or(Ok(Value::Null));
        Some(PendingCompletion {
            index: entry.index,
            id: entry.id,
            method: entry.method,
            result,
        })
    }

    pub(crate) fn take_ready_pending(&mut self) -> Vec<PendingCompletion> {
        let mut ready = Vec::new();
        let mut remaining = Vec::new();
        for entry in self.pending.drain(..) {
            match entry.result {
                Some(result) => ready.push(PendingCompletion {
                    index: entry.index,
                    id: entry.id,
                    method: entry.method,
                    result,
                }),
                None => remaining.push(entry),
            }
        }
        self.pending = remaining;
        ready
    }

    pub(crate) fn take_named_pending(&mut self, name: &str) -> Option<PendingCompletion> {
        let position = self
            .pending
            .iter()
            .position(|entry| entry.name.as_deref() == Some(name) && entry.result.is_some())?;
        let entry = self.pending.remove(position);
        let result = entry.result?;
        Some(PendingCompletion {
            index: entry.index,
            id: entry.id,
            method: entry.method,
            result,
        })
    }
}

#[derive(Default)]
pub(crate) struct CoreShared {
    state: Mutex<CoreState>,
    changed: Condvar,
}

impl CoreShared {
    pub(crate) fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn notify(&self) {
        self.changed.notify_all();
    }

    pub(crate) fn observation(&self) -> HostObservation {
        let state = self.lock();
        HostObservation {
            host_requests: state.requests.clone(),
            logs: state.logs.clone(),
            statuses: state.statuses.clone(),
            required: state.required.clone(),
        }
    }

    pub(crate) fn finished(&self, request: u64) -> Option<Result<Value, PluginError>> {
        self.lock().finished.get(&request).cloned()
    }

    pub(crate) fn wait_for_finished(
        &self,
        request: u64,
        timeout: Duration,
    ) -> Option<Result<Value, PluginError>> {
        let deadline = Instant::now() + timeout;
        let mut state = self.lock();
        loop {
            if let Some(result) = state.finished.get(&request) {
                return Some(result.clone());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            state = self
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|error| error.into_inner())
                .0;
        }
    }

    pub(crate) fn take_named_pending(&self, name: &str) -> Option<PendingCompletion> {
        self.lock().take_named_pending(name)
    }

    pub(crate) fn finish_record(&self, index: usize, failed: bool) {
        self.lock().finish_record(index, failed);
        self.notify();
    }
}

pub(crate) fn complete_pending(
    host: &PluginHost,
    plugin: &str,
    shared: &CoreShared,
    completion: PendingCompletion,
) {
    if let Some(job) = opened_job(&completion.method, &completion.result) {
        shared.lock().jobs.open(job);
    }
    let failed = completion.result.is_err();
    host.release_host_request(plugin, &completion.id);
    let _ = host.respond(plugin, completion.id, completion.result);
    shared.finish_record(completion.index, failed);
}
