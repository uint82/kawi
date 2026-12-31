use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::host::InvocationSettle;

#[derive(Clone, Default)]
pub(crate) struct InvocationWait {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

#[derive(Default)]
struct Inner {
    generation: u64,
    active: Option<u64>,
    last_finished: Option<u64>,
    waiting: bool,
    sync_request: Option<u64>,
    async_requests: BTreeSet<u64>,
    held: BTreeSet<u64>,
}

fn is_settled(inner: &Inner, request: u64) -> bool {
    (inner.waiting
        && inner
            .async_requests
            .iter()
            .all(|id| inner.held.contains(id)))
        || inner
            .sync_request
            .is_some_and(|id| inner.held.contains(&id) && inner.active == Some(request))
}

impl InvocationWait {
    pub(crate) fn begin(&self, request: u64) {
        let mut inner = self.lock();
        inner.active = Some(request);
        inner.waiting = false;
        inner.sync_request = None;
        inner.async_requests.clear();
        inner.held.clear();
        inner.generation = inner.generation.wrapping_add(1);
        self.shared.changed.notify_all();
    }

    pub(crate) fn finish(&self, request: u64) {
        let mut inner = self.lock();
        if inner.active == Some(request) {
            inner.active = None;
            inner.waiting = false;
            inner.sync_request = None;
            inner.async_requests.clear();
            inner.held.clear();
        }
        inner.last_finished = Some(request);
        inner.generation = inner.generation.wrapping_add(1);
        self.shared.changed.notify_all();
    }

    pub(crate) fn settle(&self, request: u64, timeout: Duration) -> InvocationSettle {
        let deadline = Instant::now() + timeout;
        let mut inner = self.lock();
        loop {
            if inner.active == Some(request) {
                if is_settled(&inner, request) {
                    return InvocationSettle::Settled;
                }
            } else if inner.last_finished == Some(request) {
                return InvocationSettle::Finished;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return InvocationSettle::TimedOut;
            }
            inner = self.wait_timeout(inner, remaining);
        }
    }

    #[cfg(test)]
    pub(crate) fn wait_until_settled(&self, request: u64, timeout: Duration) -> bool {
        self.settle(request, timeout) == InvocationSettle::Settled
    }

    pub(crate) fn begin_sync_request(&self, id: u64) {
        let mut inner = self.lock();
        inner.sync_request = Some(id);
        self.shared.changed.notify_all();
    }

    pub(crate) fn end_sync_request(&self, id: u64) {
        let mut inner = self.lock();
        if inner.sync_request == Some(id) {
            inner.sync_request = None;
            self.shared.changed.notify_all();
        }
    }

    pub(crate) fn begin_async_request(&self, id: u64) {
        self.lock().async_requests.insert(id);
    }

    pub(crate) fn end_async_request(&self, id: u64) {
        let mut inner = self.lock();
        if inner.async_requests.remove(&id) {
            inner.held.remove(&id);
            self.shared.changed.notify_all();
        }
    }

    pub(crate) fn hold_request(&self, id: u64) {
        let mut inner = self.lock();
        inner.held.insert(id);
        self.shared.changed.notify_all();
    }

    pub(crate) fn release_request(&self, id: u64) {
        let mut inner = self.lock();
        if inner.held.remove(&id) {
            self.shared.changed.notify_all();
        }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.lock().generation
    }

    pub(crate) fn park(&self, seen: u64) {
        let mut inner = self.lock();
        if inner.generation != seen {
            return;
        }
        inner.waiting = true;
        self.shared.changed.notify_all();
        while inner.generation == seen {
            inner = self.wait(inner);
        }
        inner.waiting = false;
    }

    pub(crate) fn wake(&self) {
        let mut inner = self.lock();
        inner.generation = inner.generation.wrapping_add(1);
        inner.waiting = false;
        self.shared.changed.notify_all();
    }

    fn wait<'a>(&'a self, inner: MutexGuard<'a, Inner>) -> MutexGuard<'a, Inner> {
        self.shared
            .changed
            .wait(inner)
            .unwrap_or_else(|error| error.into_inner())
    }

    fn wait_timeout<'a>(
        &'a self,
        inner: MutexGuard<'a, Inner>,
        timeout: Duration,
    ) -> MutexGuard<'a, Inner> {
        self.shared
            .changed
            .wait_timeout(inner, timeout)
            .unwrap_or_else(|error| error.into_inner())
            .0
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.shared
            .inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn a_self_wake_does_not_mark_the_invocation_waiting() {
        let wait = InvocationWait::default();
        wait.begin(7);
        let seen = wait.generation();
        wait.wake();
        wait.park(seen);
        assert!(!wait.wait_until_settled(7, Duration::ZERO));
    }

    #[test]
    fn a_wake_clears_a_recorded_wait() {
        let wait = InvocationWait::default();
        wait.begin(8);
        let seen = wait.generation();
        let parking = wait.clone();
        let thread = thread::spawn(move || parking.park(seen));
        assert!(wait.wait_until_settled(8, Duration::from_secs(1)));
        wait.wake();
        thread.join().unwrap();
        assert!(!wait.wait_until_settled(8, Duration::ZERO));
    }

    #[test]
    fn a_held_sync_request_settles_until_released() {
        let wait = InvocationWait::default();
        wait.begin(10);
        wait.begin_sync_request(3);
        assert!(!wait.wait_until_settled(10, Duration::ZERO));
        wait.hold_request(3);
        assert!(wait.wait_until_settled(10, Duration::ZERO));
        wait.release_request(3);
        assert!(!wait.wait_until_settled(10, Duration::ZERO));
        wait.end_sync_request(3);
    }

    #[test]
    fn an_unheld_async_request_keeps_the_invocation_unsettled() {
        let wait = InvocationWait::default();
        wait.begin(11);
        wait.begin_async_request(4);
        let seen = wait.generation();
        let parking = wait.clone();
        let thread = thread::spawn(move || parking.park(seen));
        assert!(!wait.wait_until_settled(11, Duration::from_millis(30)));
        wait.hold_request(4);
        assert!(wait.wait_until_settled(11, Duration::from_secs(1)));
        wait.release_request(4);
        assert!(!wait.wait_until_settled(11, Duration::ZERO));
        wait.end_async_request(4);
        assert!(wait.wait_until_settled(11, Duration::from_secs(1)));
        wait.wake();
        thread.join().unwrap();
    }

    #[test]
    fn a_finished_request_is_not_settled() {
        let wait = InvocationWait::default();
        wait.begin(9);
        wait.finish(9);
        assert!(!wait.wait_until_settled(9, Duration::ZERO));
    }
}
