use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::host::{send_event, PluginHostEvent};
use crate::protocol::{RpcError, PLUGIN_UNAVAILABLE};

use super::cancellation::Cancellation;
use super::wait::InvocationWait;

const HOST_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub type PendingCalls = Arc<Mutex<BTreeMap<u64, PendingReply>>>;

pub(crate) struct PendingReply {
    sender: Option<Sender<Result<Value, RpcError>>>,
    result: Option<Result<Value, RpcError>>,
    waker: Option<Waker>,
}

impl PendingReply {
    fn synchronous(sender: Sender<Result<Value, RpcError>>) -> Self {
        Self {
            sender: Some(sender),
            result: None,
            waker: None,
        }
    }

    fn asynchronous() -> Self {
        Self {
            sender: None,
            result: None,
            waker: None,
        }
    }

    pub(crate) fn complete(&mut self, result: Result<Value, RpcError>) -> Option<Waker> {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(result);
            return None;
        }
        if self.result.is_some() {
            return None;
        }
        self.result = Some(result);
        self.waker.take()
    }

    fn poll(&mut self, waker: &Waker) -> Poll<Result<Value, RpcError>> {
        if let Some(result) = self.result.take() {
            return Poll::Ready(result);
        }
        if self
            .waker
            .as_ref()
            .is_none_or(|existing| !existing.will_wake(waker))
        {
            self.waker = Some(waker.clone());
        }
        Poll::Pending
    }
}

#[derive(Clone, Default)]
pub(crate) struct OperationWakes {
    state: Arc<Mutex<WakeState>>,
}

#[derive(Default)]
struct WakeState {
    epoch: u64,
    wakers: Vec<Waker>,
}

impl OperationWakes {
    pub(crate) fn epoch(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .epoch
    }

    pub(crate) fn register(&self, waker: &Waker, epoch: u64) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.epoch != epoch {
            return false;
        }
        if !state
            .wakers
            .iter()
            .any(|existing| existing.will_wake(waker))
        {
            state.wakers.push(waker.clone());
        }
        true
    }

    pub(crate) fn wake_all(&self) {
        let wakers = {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            state.epoch = state.epoch.wrapping_add(1);
            std::mem::take(&mut state.wakers)
        };
        for waker in wakers {
            waker.wake();
        }
    }
}

pub(crate) struct PendingRequest {
    bridge: HostBridge,
    id: u64,
    done: bool,
}

impl PendingRequest {
    pub(crate) fn poll(&mut self, waker: &Waker) -> Poll<Result<Value, RpcError>> {
        if self.done {
            return Poll::Ready(Err(RpcError::new(
                PLUGIN_UNAVAILABLE,
                "host request already completed",
            )));
        }
        let mut map = self
            .bridge
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let result = match map.get_mut(&self.id) {
            Some(reply) => reply.poll(waker),
            None => Poll::Ready(Err(RpcError::new(
                PLUGIN_UNAVAILABLE,
                "host request canceled",
            ))),
        };
        if result.is_ready() {
            map.remove(&self.id);
            self.done = true;
            self.bridge.wait.end_async_request(self.id);
        }
        result
    }
}

impl Drop for PendingRequest {
    fn drop(&mut self) {
        if !self.done {
            self.bridge
                .pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&self.id);
            self.bridge.wait.end_async_request(self.id);
        }
    }
}

#[derive(Clone)]
pub struct CallDeadline {
    timeout: Duration,
    deadline: Arc<Mutex<Option<Instant>>>,
}

impl CallDeadline {
    pub(crate) fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            deadline: Arc::new(Mutex::new(None)),
        }
    }

    fn begin(&self) {
        *self
            .deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(Instant::now() + self.timeout);
    }

    fn clear(&self) {
        *self
            .deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }

    pub(crate) fn pause(&self) -> Option<Instant> {
        self.deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    pub(crate) fn resume(&self, paused: Option<Instant>) {
        *self
            .deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner()) =
            paused.map(|_| Instant::now() + self.timeout);
    }

    pub(crate) fn remaining(&self) -> Option<Duration> {
        self.deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub(crate) fn expired(&self) -> bool {
        self.remaining()
            .is_some_and(|remaining| remaining.is_zero())
    }
}

#[derive(Clone)]
pub struct HostBridge {
    plugin: String,
    events: Sender<PluginHostEvent>,
    wake: Sender<()>,
    next_id: Arc<AtomicU64>,
    pending: PendingCalls,
    deadline: CallDeadline,
    cancellation: Cancellation,
    operation_wakes: OperationWakes,
    wait: InvocationWait,
}

pub(crate) struct HostBridgeConfig {
    pub(crate) plugin: String,
    pub(crate) events: Sender<PluginHostEvent>,
    pub(crate) wake: Sender<()>,
    pub(crate) pending: PendingCalls,
    pub(crate) cancellation: Cancellation,
    pub(crate) timeout: Duration,
    pub(crate) operation_wakes: OperationWakes,
    pub(crate) wait: InvocationWait,
}

impl HostBridge {
    pub fn new(config: HostBridgeConfig) -> Self {
        Self {
            plugin: config.plugin,
            events: config.events,
            wake: config.wake,
            next_id: Arc::new(AtomicU64::new(1)),
            pending: config.pending,
            deadline: CallDeadline::new(config.timeout),
            cancellation: config.cancellation,
            operation_wakes: config.operation_wakes,
            wait: config.wait,
        }
    }

    pub(crate) fn begin_call(&self) {
        self.deadline.begin();
    }

    pub(crate) fn clear_call(&self) {
        self.deadline.clear();
    }

    pub(crate) fn call_expired(&self) -> bool {
        self.deadline.expired()
    }

    pub(crate) fn cancellation(&self) -> Option<crate::error::PluginError> {
        self.cancellation.error()
    }

    pub(crate) fn deadline(&self) -> CallDeadline {
        self.deadline.clone()
    }

    pub(crate) fn operation_wakes(&self) -> OperationWakes {
        self.operation_wakes.clone()
    }

    pub(crate) fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let timeout = self.deadline.remaining().unwrap_or(HOST_REQUEST_TIMEOUT);
        if timeout.is_zero() || self.cancellation.is_requested() {
            return Err(RpcError::new(
                PLUGIN_UNAVAILABLE,
                format!("host request canceled: {method}"),
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (response_tx, response_rx) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id, PendingReply::synchronous(response_tx));
        if self.cancellation.is_requested() {
            self.pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id);
            return Err(RpcError::new(PLUGIN_UNAVAILABLE, "plugin restarting"));
        }
        self.wait.begin_sync_request(id);
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::HostRequest {
                plugin: self.plugin.clone(),
                id: Value::from(id),
                method: method.to_string(),
                params,
            },
        );
        let result = response_rx
            .recv_timeout(timeout.min(HOST_REQUEST_TIMEOUT))
            .ok();
        self.wait.end_sync_request(id);
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&id);
        if self.cancellation.is_requested() {
            return Err(RpcError::new(PLUGIN_UNAVAILABLE, "plugin restarting"));
        }
        result.unwrap_or_else(|| {
            Err(RpcError::new(
                PLUGIN_UNAVAILABLE,
                format!("host request timed out: {method}"),
            ))
        })
    }

    pub(crate) fn start_request(
        &self,
        method: &str,
        params: Value,
    ) -> Result<PendingRequest, RpcError> {
        let timeout = self.deadline.remaining().unwrap_or(HOST_REQUEST_TIMEOUT);
        if timeout.is_zero() || self.cancellation.is_requested() {
            return Err(RpcError::new(
                PLUGIN_UNAVAILABLE,
                format!("host request canceled: {method}"),
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id, PendingReply::asynchronous());
        if self.cancellation.is_requested() {
            self.pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id);
            return Err(RpcError::new(PLUGIN_UNAVAILABLE, "plugin restarting"));
        }
        self.wait.begin_async_request(id);
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::HostRequest {
                plugin: self.plugin.clone(),
                id: Value::from(id),
                method: method.to_string(),
                params,
            },
        );
        Ok(PendingRequest {
            bridge: self.clone(),
            id,
            done: false,
        })
    }

    pub(crate) fn notify_request(&self, method: &str, params: Value) {
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::HostRequest {
                plugin: self.plugin.clone(),
                id: Value::Null,
                method: method.to_string(),
                params,
            },
        );
    }

    pub(crate) fn log(&self, line: String) {
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::Log {
                plugin: self.plugin.clone(),
                line,
            },
        );
    }
}

pub fn pending_calls() -> PendingCalls {
    Arc::new(Mutex::new(BTreeMap::new()))
}

pub fn fail_pending(pending: &PendingCalls, error: RpcError) {
    let calls = {
        let mut pending = pending.lock().unwrap_or_else(|error| error.into_inner());
        std::mem::take(&mut *pending)
    };
    let mut wakers = Vec::new();
    for (_, mut reply) in calls {
        if let Some(waker) = reply.complete(Err(error.clone())) {
            wakers.push(waker);
        }
    }
    for waker in wakers {
        waker.wake();
    }
}
