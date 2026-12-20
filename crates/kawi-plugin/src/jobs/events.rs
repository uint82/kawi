use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::protocol::{ProcessJobEvent, MAX_JOB_EVENT_QUEUE_BYTES, MAX_JOB_EVENT_QUEUE_ITEMS};

struct QueueState {
    events: VecDeque<ProcessJobEvent>,
    bytes: usize,
    discard: bool,
    closed: bool,
}

pub(super) struct JobEventQueue {
    state: Mutex<QueueState>,
    space: Condvar,
}

impl JobEventQueue {
    pub(super) fn new() -> Self {
        Self {
            state: Mutex::new(QueueState {
                events: VecDeque::new(),
                bytes: 0,
                discard: false,
                closed: false,
            }),
            space: Condvar::new(),
        }
    }

    pub(super) fn push(&self, event: ProcessJobEvent) -> bool {
        let size = event.size();
        if size > MAX_JOB_EVENT_QUEUE_BYTES {
            return false;
        }
        let mut state = lock(&self.state);
        while !state.closed
            && !state.discard
            && !state.events.is_empty()
            && (state.events.len() >= MAX_JOB_EVENT_QUEUE_ITEMS
                || state.bytes + size > MAX_JOB_EVENT_QUEUE_BYTES)
        {
            state = self
                .space
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
        if state.closed || state.discard {
            return false;
        }
        state.events.push_back(event);
        state.bytes += size;
        true
    }

    pub(super) fn drain(&self, limit: usize) -> Vec<ProcessJobEvent> {
        let mut state = lock(&self.state);
        let count = limit.min(state.events.len());
        let events = state.events.drain(..count).collect::<Vec<_>>();
        state.bytes = state.events.iter().map(ProcessJobEvent::size).sum();
        drop(state);
        self.space.notify_all();
        events
    }

    pub(super) fn discard(&self) {
        let mut state = lock(&self.state);
        state.events.clear();
        state.bytes = 0;
        state.discard = true;
        drop(state);
        self.space.notify_all();
    }

    pub(super) fn close(&self) {
        let mut state = lock(&self.state);
        state.events.clear();
        state.bytes = 0;
        state.closed = true;
        state.discard = true;
        drop(state);
        self.space.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
