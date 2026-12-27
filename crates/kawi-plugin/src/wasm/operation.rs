use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use serde_json::{json, Value};
use wasmtime::component::{Destination, FutureProducer, StreamProducer, StreamResult};
use wasmtime::{Result as WasmResult, StoreContextMut};

use super::bindings::kawi::plugin::types::Error;
use super::bridge::{HostBridge, PendingRequest};
use super::convert::error_from_rpc;
use super::state::WasmState;
use crate::protocol::RpcError;

pub(crate) struct OperationConfig {
    pub(crate) job: u64,
    pub(crate) bridge: HostBridge,
    pub(crate) poll_method: &'static str,
    pub(crate) status_method: &'static str,
    pub(crate) cancel_method: &'static str,
}

pub(crate) struct Batch<T> {
    pub(crate) events: Vec<T>,
    pub(crate) exited: bool,
}

#[derive(Clone, Copy)]
enum RequestKind {
    Poll,
    Status,
}

struct State<T, S> {
    events: VecDeque<T>,
    terminal: Option<Result<S, Error>>,
    in_flight: Option<(RequestKind, PendingRequest)>,
    exited: bool,
    cancel_requested: bool,
    stream_closed: bool,
    future_taken: bool,
    epoch: u64,
    stream_waker: Option<Waker>,
    future_waker: Option<Waker>,
}

pub(crate) struct Operation<T, S> {
    inner: Arc<Inner<T, S>>,
}

impl<T, S> Clone for Operation<T, S> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

struct Inner<T, S> {
    config: OperationConfig,
    decode_batch: fn(Value) -> Result<Batch<T>, RpcError>,
    decode_status: fn(Value) -> Result<S, RpcError>,
    is_running: fn(&S) -> bool,
    state: Mutex<State<T, S>>,
}

enum Drive {
    Changed,
    Pending,
}

impl<T, S> Operation<T, S>
where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    pub(crate) fn new(
        config: OperationConfig,
        decode_batch: fn(Value) -> Result<Batch<T>, RpcError>,
        decode_status: fn(Value) -> Result<S, RpcError>,
        is_running: fn(&S) -> bool,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                config,
                decode_batch,
                decode_status,
                is_running,
                state: Mutex::new(State {
                    events: VecDeque::new(),
                    terminal: None,
                    in_flight: None,
                    exited: false,
                    cancel_requested: false,
                    stream_closed: false,
                    future_taken: false,
                    epoch: 0,
                    stream_waker: None,
                    future_waker: None,
                }),
            }),
        }
    }

    pub(crate) fn stream(&self) -> OperationStream<T, S> {
        OperationStream {
            inner: Arc::clone(&self.inner),
        }
    }

    pub(crate) fn future(&self) -> OperationFuture<T, S> {
        OperationFuture {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T, S> Inner<T, S>
where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    fn drive(&self, state: &mut State<T, S>, waker: &Waker, processed: &mut bool) -> Drive {
        if state.terminal.is_some() {
            return Drive::Changed;
        }
        if let Some((kind, request)) = state.in_flight.as_mut() {
            let kind = *kind;
            match request.poll(waker) {
                Poll::Pending => return Drive::Pending,
                Poll::Ready(result) => {
                    state.in_flight = None;
                    *processed = !self.finish_response(state, kind, result);
                    return Drive::Changed;
                }
            }
        }
        if *processed {
            let wakes = self.config.bridge.operation_wakes();
            if wakes.register(waker, state.epoch) {
                return Drive::Pending;
            }
            *processed = false;
            return Drive::Changed;
        }
        let kind = if state.cancel_requested || state.exited {
            RequestKind::Status
        } else {
            RequestKind::Poll
        };
        let method = match kind {
            RequestKind::Poll => self.config.poll_method,
            RequestKind::Status => self.config.status_method,
        };
        state.epoch = self.config.bridge.operation_wakes().epoch();
        match self
            .config
            .bridge
            .start_request(method, json!({"job": self.config.job}))
        {
            Ok(request) => {
                state.in_flight = Some((kind, request));
                Drive::Changed
            }
            Err(error) => {
                state.terminal = Some(Err(error_from_rpc(error)));
                Drive::Changed
            }
        }
    }

    fn finish_response(
        &self,
        state: &mut State<T, S>,
        kind: RequestKind,
        result: Result<Value, RpcError>,
    ) -> bool {
        let value = match result {
            Ok(value) => value,
            Err(error) => {
                state.terminal = Some(Err(error_from_rpc(error)));
                return false;
            }
        };
        match kind {
            RequestKind::Poll => {
                if state.cancel_requested {
                    state.exited = true;
                    return true;
                }
                match (self.decode_batch)(value) {
                    Ok(batch) => {
                        if !state.stream_closed {
                            state.events.extend(batch.events);
                        }
                        if batch.exited {
                            state.exited = true;
                            return true;
                        }
                        false
                    }
                    Err(error) => {
                        state.terminal = Some(Err(error_from_rpc(error)));
                        false
                    }
                }
            }
            RequestKind::Status => match (self.decode_status)(value) {
                Ok(status) => {
                    if (self.is_running)(&status) {
                        state.exited = true;
                        false
                    } else {
                        state.terminal = Some(Ok(status));
                        false
                    }
                }
                Err(error) => {
                    state.terminal = Some(Err(error_from_rpc(error)));
                    false
                }
            },
        }
    }
}

fn cancel<T, S>(inner: &Inner<T, S>, state: &mut State<T, S>) {
    if state.cancel_requested || state.future_taken {
        return;
    }
    state.cancel_requested = true;
    state.stream_closed = true;
    state.events.clear();
    state.in_flight = None;
    inner
        .config
        .bridge
        .notify_request(inner.config.cancel_method, json!({"job": inner.config.job}));
}

pub(crate) struct OperationStream<T, S> {
    inner: Arc<Inner<T, S>>,
}

impl<T, S> Drop for OperationStream<T, S> {
    fn drop(&mut self) {
        let mut state = lock(&self.inner.state);
        cancel(&self.inner, &mut state);
        let waker = state.future_waker.take();
        drop(state);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T, S> StreamProducer<WasmState> for OperationStream<T, S>
where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    type Item = T;
    type Buffer = Option<T>;

    fn poll_produce(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        _store: StoreContextMut<'_, WasmState>,
        mut destination: Destination<'_, T, Option<T>>,
        finish: bool,
    ) -> Poll<WasmResult<StreamResult>> {
        let mut state = lock(&self.inner.state);
        state.stream_waker = None;
        if finish {
            cancel(&self.inner, &mut state);
            let future_waker = state.future_waker.take();
            drop(state);
            if let Some(waker) = future_waker {
                waker.wake();
            }
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        if state.future_taken {
            return Poll::Ready(Ok(StreamResult::Dropped));
        }
        let mut processed = false;
        loop {
            if let Some(item) = state.events.pop_front() {
                destination.set_buffer(Some(item));
                let wake = if state.events.is_empty() {
                    state.future_waker.take()
                } else {
                    None
                };
                drop(state);
                if let Some(waker) = wake {
                    waker.wake();
                }
                return Poll::Ready(Ok(StreamResult::Completed));
            }
            if state.terminal.is_some() {
                let wake = state.future_waker.take();
                drop(state);
                if let Some(waker) = wake {
                    waker.wake();
                }
                return Poll::Ready(Ok(StreamResult::Dropped));
            }
            match self
                .inner
                .drive(&mut state, context.waker(), &mut processed)
            {
                Drive::Changed => continue,
                Drive::Pending => {
                    state.stream_waker = Some(context.waker().clone());
                    return Poll::Pending;
                }
            }
        }
    }
}

pub(crate) struct OperationFuture<T, S> {
    inner: Arc<Inner<T, S>>,
}

impl<T, S> FutureProducer<WasmState> for OperationFuture<T, S>
where
    T: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    type Item = Result<S, Error>;

    fn poll_produce(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        _store: StoreContextMut<'_, WasmState>,
        finish: bool,
    ) -> Poll<WasmResult<Option<Self::Item>>> {
        if finish {
            return Poll::Ready(Ok(None));
        }
        let mut state = lock(&self.inner.state);
        state.future_waker = None;
        if state.future_taken {
            return Poll::Pending;
        }
        let mut processed = false;
        loop {
            if let Some(terminal) = state.terminal.take() {
                if state.events.is_empty() {
                    state.future_taken = true;
                    state.future_waker = None;
                    let stream_waker = state.stream_waker.take();
                    drop(state);
                    if let Some(waker) = stream_waker {
                        waker.wake();
                    }
                    return Poll::Ready(Ok(Some(terminal)));
                }
                state.terminal = Some(terminal);
                state.future_waker = Some(context.waker().clone());
                let stream_waker = state.stream_waker.take();
                drop(state);
                if let Some(waker) = stream_waker {
                    waker.wake();
                }
                return Poll::Pending;
            }
            if !state.events.is_empty() {
                state.future_waker = Some(context.waker().clone());
                let stream_waker = state.stream_waker.take();
                drop(state);
                if let Some(waker) = stream_waker {
                    waker.wake();
                }
                return Poll::Pending;
            }
            match self
                .inner
                .drive(&mut state, context.waker(), &mut processed)
            {
                Drive::Changed => continue,
                Drive::Pending => {
                    state.future_waker = Some(context.waker().clone());
                    return Poll::Pending;
                }
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
