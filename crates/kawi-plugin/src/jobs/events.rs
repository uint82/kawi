use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::memory::PluginMemory;
use crate::protocol::{ProcessJobEvent, MAX_JOB_EVENT_QUEUE_BYTES, MAX_JOB_EVENT_QUEUE_ITEMS};

struct QueueState {
    events: VecDeque<ProcessJobEvent>,
    bytes: usize,
    discard: bool,
    closed: bool,
    notified: bool,
}

pub(super) struct JobEventQueue {
    state: Mutex<QueueState>,
    space: Condvar,
    memory: PluginMemory,
}

impl JobEventQueue {
    pub(super) fn new(memory: PluginMemory) -> Self {
        Self {
            state: Mutex::new(QueueState {
                events: VecDeque::new(),
                bytes: 0,
                discard: false,
                closed: false,
                notified: false,
            }),
            space: Condvar::new(),
            memory,
        }
    }

    pub(super) fn push(&self, event: ProcessJobEvent) -> bool {
        self.push_event(event, false)
    }

    pub(super) fn push_background(&self, event: ProcessJobEvent) -> bool {
        self.push_event(event, true)
    }

    fn push_event(&self, event: ProcessJobEvent, background: bool) -> bool {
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
        self.memory.set_events(state.bytes);
        if !background || state.notified {
            return !background;
        }
        state.notified = true;
        true
    }

    pub(super) fn drain(&self, limit: usize) -> Vec<ProcessJobEvent> {
        self.drain_events(limit, false).0
    }

    pub(super) fn drain_background(&self, limit: usize) -> (Vec<ProcessJobEvent>, bool) {
        self.drain_events(limit, true)
    }

    fn drain_events(&self, limit: usize, background: bool) -> (Vec<ProcessJobEvent>, bool) {
        let mut state = lock(&self.state);
        let count = limit.min(state.events.len());
        let events = state.events.drain(..count).collect::<Vec<_>>();
        state.bytes = state.events.iter().map(ProcessJobEvent::size).sum();
        self.memory.set_events(state.bytes);
        let renotify = background && !state.events.is_empty();
        if background && !renotify {
            state.notified = false;
        }
        drop(state);
        self.space.notify_all();
        (events, renotify)
    }

    pub(super) fn rearm(&self) -> bool {
        let mut state = lock(&self.state);
        state.notified = false;
        !state.events.is_empty()
    }

    pub(super) fn discard(&self) {
        let mut state = lock(&self.state);
        state.events.clear();
        state.bytes = 0;
        state.discard = true;
        self.memory.set_events(0);
        drop(state);
        self.space.notify_all();
    }

    pub(super) fn close(&self) {
        let mut state = lock(&self.state);
        state.events.clear();
        state.bytes = 0;
        state.closed = true;
        state.discard = true;
        state.notified = false;
        self.memory.set_events(0);
        drop(state);
        self.space.notify_all();
    }
}

impl Drop for JobEventQueue {
    fn drop(&mut self) {
        self.memory.set_events(0);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
