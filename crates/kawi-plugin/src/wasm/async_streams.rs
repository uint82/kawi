use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use serde_json::Value;

use super::bridge::{CallDeadline, HostBridge, PendingRequest};
use super::wait::InvocationWait;
use crate::protocol::RpcError;

pub(crate) fn block_on<F: Future>(
    future: F,
    deadline: &CallDeadline,
    wait: &InvocationWait,
) -> F::Output {
    let mut future = std::pin::pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker { wait: wait.clone() }));
    let mut context = Context::from_waker(&waker);
    loop {
        let seen = wait.generation();
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => {
                let paused = deadline.pause();
                wait.park(seen);
                deadline.resume(paused);
            }
        }
    }
}

struct ThreadWaker {
    wait: InvocationWait,
}

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.wait.wake();
    }
}

pub(crate) struct HostRequestFuture {
    request: Option<PendingRequest>,
    failure: Option<RpcError>,
}

impl Future for HostRequestFuture {
    type Output = Result<Value, RpcError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(error) = self.failure.take() {
            return Poll::Ready(Err(error));
        }
        let Some(request) = self.request.as_mut() else {
            return Poll::Ready(Err(RpcError::new(
                crate::protocol::PLUGIN_UNAVAILABLE,
                "host request dropped",
            )));
        };
        match request.poll(context.waker()) {
            Poll::Ready(result) => {
                self.request = None;
                Poll::Ready(result)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(crate) fn interactive_request(
    bridge: HostBridge,
    method: &'static str,
    params: Value,
) -> HostRequestFuture {
    match bridge.start_request(method, params) {
        Ok(request) => HostRequestFuture {
            request: Some(request),
            failure: None,
        },
        Err(error) => HostRequestFuture {
            request: None,
            failure: Some(error),
        },
    }
}
