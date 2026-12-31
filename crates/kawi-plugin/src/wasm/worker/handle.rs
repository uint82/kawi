use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::capability::Capability;
use crate::error::PluginError;
use crate::host::{InvocationSettle, PluginStatus};
use crate::protocol::{InvocationContext, RpcError};
use crate::NotifyOutcome;

use super::super::bridge::OperationWakes;
use super::super::cancellation::Cancellation;
use super::super::state::{fail_pending, PendingCalls};
use super::super::wait::InvocationWait;

pub enum WasmCommand {
    Activate,
    Invoke {
        request: u64,
        command: String,
        args: Value,
        context: InvocationContext,
    },
    Notify {
        event: String,
        payload: Value,
    },
    Callback {
        registration: u64,
        event: String,
        payload: Value,
    },
    TimerCallback {
        timer: u64,
        payload: Option<String>,
    },
    JobCallback {
        job: u64,
    },
    Barrier(SyncSender<()>),
    Restart,
    Shutdown,
}

pub(crate) struct WasmWorkerHandle {
    pub commands: SyncSender<WasmCommand>,
    pub(super) status: Arc<Mutex<PluginStatus>>,
    pub(super) event_filter: Arc<Mutex<BTreeSet<String>>>,
    pub(super) pending: PendingCalls,
    pub(super) cancellation: Cancellation,
    pub(super) requirements: Arc<BTreeMap<String, Vec<Capability>>>,
    pub(super) operation_wakes: OperationWakes,
    pub(super) wait: InvocationWait,
}

impl WasmWorkerHandle {
    pub(crate) fn activate(&self) -> Result<(), PluginError> {
        self.commands
            .try_send(WasmCommand::Activate)
            .map_err(|_| PluginError::WorkerStopped)
    }

    pub(crate) fn notify(&self, event: &str, payload: Value) -> NotifyOutcome {
        if !self
            .event_filter
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains(event)
        {
            return NotifyOutcome::NotSubscribed;
        }
        match self.commands.try_send(WasmCommand::Notify {
            event: event.to_string(),
            payload,
        }) {
            Ok(()) => NotifyOutcome::Queued,
            Err(TrySendError::Full(_)) => NotifyOutcome::Overflow,
            Err(TrySendError::Disconnected(_)) => NotifyOutcome::NotRunning,
        }
    }

    pub(crate) fn callback(
        &self,
        registration: u64,
        event: &str,
        payload: Value,
    ) -> Result<NotifyOutcome, PluginError> {
        match self.commands.try_send(WasmCommand::Callback {
            registration,
            event: event.to_string(),
            payload,
        }) {
            Ok(()) => Ok(NotifyOutcome::Queued),
            Err(TrySendError::Full(_)) => Ok(NotifyOutcome::Overflow),
            Err(TrySendError::Disconnected(_)) => Ok(NotifyOutcome::NotRunning),
        }
    }

    pub(crate) fn timer_callback(
        &self,
        timer: u64,
        payload: Option<String>,
    ) -> Result<NotifyOutcome, PluginError> {
        match self
            .commands
            .try_send(WasmCommand::TimerCallback { timer, payload })
        {
            Ok(()) => Ok(NotifyOutcome::Queued),
            Err(TrySendError::Full(_)) => Ok(NotifyOutcome::Overflow),
            Err(TrySendError::Disconnected(_)) => Ok(NotifyOutcome::NotRunning),
        }
    }

    pub(crate) fn job_callback(&self, job: u64) -> Result<NotifyOutcome, PluginError> {
        match self.commands.try_send(WasmCommand::JobCallback { job }) {
            Ok(()) => Ok(NotifyOutcome::Queued),
            Err(TrySendError::Full(_)) => Ok(NotifyOutcome::Overflow),
            Err(TrySendError::Disconnected(_)) => Ok(NotifyOutcome::NotRunning),
        }
    }

    pub(crate) fn respond(
        &self,
        id: Value,
        result: Result<Value, RpcError>,
    ) -> Result<(), PluginError> {
        let id = id
            .as_u64()
            .ok_or_else(|| PluginError::Protocol("invalid host request id".to_string()))?;
        let waker = {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(reply) = pending.get_mut(&id) else {
                return Ok(());
            };
            reply.complete(result)
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        Ok(())
    }

    pub(crate) fn wait_until_idle(&self, timeout: std::time::Duration) -> Result<(), PluginError> {
        let (done, idle) = sync_channel(1);
        self.commands
            .send(WasmCommand::Barrier(done))
            .map_err(|_| PluginError::WorkerStopped)?;
        match idle.recv_timeout(timeout) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(PluginError::Timeout),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(PluginError::WorkerStopped),
        }
    }

    pub(crate) fn wake_operations(&self) {
        self.operation_wakes.wake_all();
    }

    pub(crate) fn status(&self) -> PluginStatus {
        self.status
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn requirements(&self, command: &str) -> Option<&[Capability]> {
        self.requirements.get(command).map(Vec::as_slice)
    }

    pub(crate) fn settle_invocation(
        &self,
        request: u64,
        timeout: std::time::Duration,
    ) -> InvocationSettle {
        self.wait.settle(request, timeout)
    }

    pub(crate) fn hold_request(&self, id: u64) {
        self.wait.hold_request(id);
    }

    pub(crate) fn release_request(&self, id: u64) {
        self.wait.release_request(id);
    }

    #[cfg(test)]
    pub(crate) fn wait_until_settled(&self, request: u64, timeout: std::time::Duration) -> bool {
        self.wait.wait_until_settled(request, timeout)
    }

    pub(crate) fn restart(&self) -> Result<(), PluginError> {
        self.cancellation.request_restart();
        self.cancel_pending("plugin restarting");
        self.wake_operations();
        self.commands
            .try_send(WasmCommand::Restart)
            .map_err(|_| PluginError::WorkerStopped)
    }

    pub(crate) fn shutdown(&self) {
        self.cancellation.request_shutdown();
        self.cancel_pending("plugin stopped");
        self.wake_operations();
        // Cancellation lets the worker exit even when the bounded queue is full.
        let _ = self.commands.try_send(WasmCommand::Shutdown);
    }

    fn cancel_pending(&self, reason: &str) {
        fail_pending(
            &self.pending,
            RpcError::new(crate::protocol::PLUGIN_UNAVAILABLE, reason),
        );
    }

    pub(crate) fn invoke(
        &self,
        request: u64,
        command: String,
        args: Value,
        context: InvocationContext,
    ) -> Result<(), PluginError> {
        self.commands
            .try_send(WasmCommand::Invoke {
                request,
                command,
                args,
                context,
            })
            .map_err(|_| PluginError::QueueFull)
    }
}
