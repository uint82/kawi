use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Sender, SyncSender};
#[cfg(feature = "wasm")]
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::capability::{
    is_callback_allowed, is_event_allowed, is_timer_callback_allowed, Capability,
    CapabilityRegistry,
};
use crate::environment::HostEnvironment;
use crate::error::PluginError;
use crate::jobs::JobManager;
use crate::manifest::LoadedPlugin;
use crate::memory::{PluginMemory, PluginMemoryStats};
use crate::payload_size::payload_too_large;
use crate::protocol::{
    InvocationContext, ProcessJobEvent, ProcessJobParams, ProcessOpenParams, ProcessOpenResult,
    ProcessSignalParams, ProcessStatusResult, ProcessWriteParams, RpcError,
};
use crate::NotifyOutcome;
use kawi_process::ProcessPool;

#[cfg_attr(not(feature = "wasm"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InvocationSettle {
    Settled,
    Finished,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    Stopped,
    Starting,
    Ready,
    Backoff { remaining_ms: u64 },
    Disabled,
    Error(String),
}

#[derive(Debug)]
pub enum PluginHostEvent {
    InvocationFinished {
        plugin: String,
        request: u64,
        result: Result<Value, PluginError>,
    },
    HostRequest {
        plugin: String,
        id: Value,
        method: String,
        params: Value,
    },
    CapabilityRequired {
        plugin: String,
        capability: Capability,
    },
    Log {
        plugin: String,
        line: String,
    },
    StatusChanged {
        plugin: String,
        status: PluginStatus,
    },
    JobEvent {
        plugin: String,
        event: String,
        payload: Value,
    },
    JobReady {
        plugin: String,
        job: u64,
    },
    Flush(SyncSender<()>),
}

mod disabled;
mod host_worker;
mod lifecycle;
mod wasm;

use self::host_worker::HostWorker;

pub struct PluginHost {
    workers: HashMap<String, HostWorker>,
    plugins: HashMap<String, LoadedPlugin>,
    jobs: JobManager,
    capabilities: CapabilityRegistry,
    next_request: AtomicU64,
    environment: HostEnvironment,
    events: Sender<PluginHostEvent>,
    wake: Sender<()>,
    pool: ProcessPool,
    memory: HashMap<String, PluginMemory>,
    pending_job_callbacks: std::sync::Mutex<std::collections::BTreeSet<(String, u64)>>,
}

impl PluginHost {
    pub fn process_pool(&self) -> ProcessPool {
        self.pool.clone()
    }

    pub fn notify(
        &self,
        plugin: &str,
        event: &str,
        payload: Value,
    ) -> Result<NotifyOutcome, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        if !is_event_allowed(&self.capabilities, plugin, event) {
            return Ok(NotifyOutcome::Denied);
        }
        if payload_too_large(&payload) {
            return Ok(NotifyOutcome::Overflow);
        }
        Ok(worker.notify(event, payload))
    }

    pub fn callback(
        &self,
        plugin: &str,
        registration: u64,
        event: &str,
        payload: Value,
    ) -> Result<NotifyOutcome, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        if !is_callback_allowed(&self.capabilities, plugin, event) {
            return Ok(NotifyOutcome::Denied);
        }
        if payload_too_large(&payload) {
            return Ok(NotifyOutcome::Overflow);
        }
        worker.callback(registration, event, payload)
    }

    pub fn timer_callback(
        &self,
        plugin: &str,
        timer: u64,
        payload: Option<String>,
    ) -> Result<NotifyOutcome, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        if !is_timer_callback_allowed(&self.capabilities, plugin) {
            return Ok(NotifyOutcome::Denied);
        }
        worker.timer_callback(timer, payload)
    }

    pub fn activate(&self, plugin: &str) -> Result<(), PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        worker.activate()
    }

    pub fn invoke(
        &self,
        plugin: &str,
        command: &str,
        args: Value,
        context: InvocationContext,
    ) -> Result<u64, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        if payload_too_large(&args) {
            return Err(PluginError::Protocol(
                "invocation payload exceeds the maximum size".to_string(),
            ));
        }
        if let Some(capability) = worker
            .requirements(command)
            .unwrap_or_default()
            .iter()
            .find(|capability| !self.capabilities.has(plugin, **capability))
        {
            return Err(PluginError::Rpc(RpcError::capability_denied(
                capability.name(),
                None,
            )));
        }
        let request = self.next_request.fetch_add(1, Ordering::Relaxed);
        worker.invoke(request, command.to_string(), args, context)?;
        Ok(request)
    }

    pub fn open_job(
        &self,
        plugin: &str,
        params: ProcessOpenParams,
    ) -> Result<ProcessOpenResult, RpcError> {
        let memory = self.memory.get(plugin).cloned().unwrap_or_default();
        let plugin = self
            .plugins
            .get(plugin)
            .ok_or_else(|| RpcError::unavailable("unknown plugin"))?;
        self.jobs.open_with_memory(plugin, params, memory)
    }

    pub fn write_job(&self, plugin: &str, params: ProcessWriteParams) -> Result<(), RpcError> {
        self.jobs.write(plugin, params)
    }

    pub fn close_job_stdin(&self, plugin: &str, params: ProcessJobParams) -> Result<(), RpcError> {
        self.jobs.close_stdin(plugin, params)
    }

    pub fn signal_job(&self, plugin: &str, params: ProcessSignalParams) -> Result<(), RpcError> {
        self.jobs.signal(plugin, params)
    }

    pub fn kill_job(&self, plugin: &str, params: ProcessJobParams) -> Result<(), RpcError> {
        self.jobs.kill(plugin, params)
    }

    pub fn cancel_job(&self, plugin: &str, params: ProcessJobParams) -> Result<(), RpcError> {
        self.jobs.cancel(plugin, params)
    }

    pub fn job_status(
        &self,
        plugin: &str,
        params: ProcessJobParams,
    ) -> Result<ProcessStatusResult, RpcError> {
        self.jobs.status(plugin, params)
    }

    pub fn poll_job(
        &self,
        plugin: &str,
        params: ProcessJobParams,
    ) -> Result<Vec<ProcessJobEvent>, RpcError> {
        self.jobs.poll(plugin, params)
    }

    pub fn stop_jobs(&self, plugin: &str) {
        self.jobs.stop_plugin(plugin);
    }

    pub fn open_background_job(
        &self,
        plugin: &str,
        params: crate::protocol::ProcessOpenParams,
    ) -> Result<crate::protocol::ProcessOpenResult, crate::protocol::RpcError> {
        let loaded = self
            .plugins
            .get(plugin)
            .ok_or_else(|| crate::protocol::RpcError::invalid_params("unknown plugin"))?;
        let memory = self
            .memory
            .get(plugin)
            .cloned()
            .unwrap_or_else(PluginMemory::new);
        self.jobs.open_background(loaded, params, memory)
    }

    pub fn notify_job_ready(&self, plugin: &str, job: u64) -> Result<NotifyOutcome, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        if !crate::capability::is_job_callback_allowed(&self.capabilities, plugin) {
            return Ok(NotifyOutcome::Denied);
        }
        let outcome = worker.job_callback(job)?;
        let mut pending = self
            .pending_job_callbacks
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if matches!(outcome, NotifyOutcome::Overflow) {
            pending.insert((plugin.to_string(), job));
        } else {
            pending.remove(&(plugin.to_string(), job));
        }
        Ok(outcome)
    }

    pub fn retry_job_callbacks(&self) -> usize {
        let pending = self
            .pending_job_callbacks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        let mut delivered = 0;
        let mut remaining = Vec::new();
        for (plugin, job) in pending {
            let outcome = self
                .workers
                .get(&plugin)
                .map(|worker| worker.job_callback(job))
                .transpose()
                .ok()
                .flatten();
            match outcome {
                Some(NotifyOutcome::Overflow) => remaining.push((plugin, job)),
                Some(NotifyOutcome::Queued) => delivered += 1,
                _ => {}
            }
        }
        let mut pending = self
            .pending_job_callbacks
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        pending.clear();
        pending.extend(remaining);
        delivered
    }

    pub fn clear_job_callbacks(&self, plugin: &str) {
        self.pending_job_callbacks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .retain(|(name, _)| name != plugin);
    }

    pub(crate) fn wait_until_idle(
        &self,
        plugin: &str,
        timeout: std::time::Duration,
    ) -> Result<(), PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        worker.wait_until_idle(timeout)
    }

    pub(crate) fn flush_events(&self, timeout: std::time::Duration) -> Result<(), PluginError> {
        let (done, flushed) = sync_channel(1);
        self.events
            .send(PluginHostEvent::Flush(done))
            .map_err(|_| PluginError::WorkerStopped)?;
        match flushed.recv_timeout(timeout) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(PluginError::Timeout),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(PluginError::WorkerStopped),
        }
    }

    pub fn wake(&self, plugin: &str) {
        if let Some(worker) = self.workers.get(plugin) {
            worker.wake();
        }
    }

    pub(crate) fn settle_invocation(
        &self,
        plugin: &str,
        request: u64,
        timeout: std::time::Duration,
    ) -> InvocationSettle {
        self.workers
            .get(plugin)
            .map(|worker| worker.settle_invocation(request, timeout))
            .unwrap_or(InvocationSettle::Finished)
    }

    pub(crate) fn hold_host_request(&self, plugin: &str, id: &Value) {
        if let (Some(worker), Some(id)) = (self.workers.get(plugin), id.as_u64()) {
            worker.hold_request(id);
        }
    }

    pub(crate) fn release_host_request(&self, plugin: &str, id: &Value) {
        if let (Some(worker), Some(id)) = (self.workers.get(plugin), id.as_u64()) {
            worker.release_request(id);
        }
    }

    pub fn notify_job(
        &self,
        plugin: &str,
        event: &str,
        payload: Value,
    ) -> Result<NotifyOutcome, PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        Ok(worker.notify_internal(event, payload))
    }

    pub fn respond(
        &self,
        plugin: &str,
        id: Value,
        result: Result<Value, RpcError>,
    ) -> Result<(), PluginError> {
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        let result = match result {
            Ok(value) if payload_too_large(&value) => Err(RpcError::response_too_large()),
            result => result,
        };
        worker.respond(id, result)
    }

    pub fn restart(&self, plugin: &str) -> Result<(), PluginError> {
        self.stop_jobs(plugin);
        let worker = self
            .workers
            .get(plugin)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {plugin}")))?;
        worker.restart()
    }

    pub fn restart_all(&self) {
        self.jobs.shutdown();
        for worker in self.workers.values() {
            let _ = worker.restart();
        }
    }

    pub fn status(&self, plugin: &str) -> Option<PluginStatus> {
        self.workers.get(plugin).map(HostWorker::status)
    }

    pub fn plugins(&self) -> impl Iterator<Item = &str> {
        self.workers.keys().map(String::as_str)
    }

    pub fn set_overlay_bytes(&self, plugin: &str, bytes: usize) {
        if let Some(memory) = self.memory.get(plugin) {
            memory.set_overlay_bytes(bytes);
        }
    }

    pub fn memory_stats(&self) -> BTreeMap<String, PluginMemoryStats> {
        self.workers
            .keys()
            .filter_map(|plugin| {
                self.memory
                    .get(plugin)
                    .map(|memory| (plugin.clone(), memory.stats()))
            })
            .collect()
    }

    pub fn shutdown(&self) {
        self.jobs.shutdown();
        for worker in self.workers.values() {
            worker.shutdown();
        }
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn send_event(
    events: &Sender<PluginHostEvent>,
    wake: &Sender<()>,
    event: PluginHostEvent,
) {
    if events.send(event).is_ok() {
        let _ = wake.send(());
    }
}

#[cfg(feature = "wasm")]
pub(crate) fn set_status(
    status: &Arc<Mutex<PluginStatus>>,
    events: &Sender<PluginHostEvent>,
    wake: &Sender<()>,
    plugin: &str,
    next: PluginStatus,
) {
    let changed = {
        let mut current = status.lock().unwrap_or_else(|error| error.into_inner());
        if *current == next {
            false
        } else {
            *current = next.clone();
            true
        }
    };
    if changed {
        send_event(
            events,
            wake,
            PluginHostEvent::StatusChanged {
                plugin: plugin.to_string(),
                status: next,
            },
        );
    }
}
