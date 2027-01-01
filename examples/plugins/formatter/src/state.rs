use std::collections::BTreeSet;

use crate::config::Settings;
use crate::eligibility::BufferSnapshot;
use crate::job::ActiveJob;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Manual,
    AfterSave,
}

pub struct FormatRequest {
    pub snapshot: BufferSnapshot,
    pub settings: Settings,
    pub origin: Origin,
    pub retries: u8,
}

impl FormatRequest {
    pub fn new(snapshot: BufferSnapshot, settings: Settings, origin: Origin) -> Self {
        Self {
            snapshot,
            settings,
            origin,
            retries: 0,
        }
    }
}

pub struct Session {
    pub job: ActiveJob,
    pub timer: u64,
    pub snapshot: BufferSnapshot,
    pub settings: Settings,
    pub origin: Origin,
    pub retries: u8,
    generation: u64,
}

pub struct RuntimeState {
    active: Option<Session>,
    pending_saves: BTreeSet<u64>,
    generation: u64,
}

impl RuntimeState {
    pub const fn new() -> Self {
        Self {
            active: None,
            pending_saves: BTreeSet::new(),
            generation: 0,
        }
    }

    pub fn attach(&mut self, request: FormatRequest, job: ActiveJob, timer: u64) {
        let FormatRequest {
            snapshot,
            settings,
            origin,
            retries,
        } = request;
        self.generation = self.generation.wrapping_add(1);
        self.active = Some(Session {
            job,
            timer,
            snapshot,
            settings,
            origin,
            retries,
            generation: self.generation,
        });
    }

    pub fn take(&mut self) -> Option<Session> {
        if self.active.is_some() {
            self.generation = self.generation.wrapping_add(1);
        }
        self.active.take()
    }

    pub fn take_for_job(&mut self, job: u64) -> Option<Session> {
        if self
            .active
            .as_ref()
            .is_some_and(|session| session.job.id() == job)
        {
            self.active.take()
        } else {
            None
        }
    }

    pub fn take_for_timer(&mut self, timer: u64) -> Option<Session> {
        if self
            .active
            .as_ref()
            .is_some_and(|session| session.timer == timer)
        {
            self.take()
        } else {
            None
        }
    }

    pub fn cancel_buffer(&mut self, buffer: u64) -> Option<Session> {
        self.take_matching(|session| session.snapshot.buffer == buffer)
    }

    pub fn close_buffer(&mut self, buffer: u64) -> Option<Session> {
        self.clear_save(buffer);
        self.cancel_buffer(buffer)
    }

    pub fn expect_save(&mut self, buffer: u64) {
        self.pending_saves.insert(buffer);
    }

    pub fn consume_save(&mut self, buffer: u64) -> bool {
        self.pending_saves.remove(&buffer)
    }

    pub fn clear_save(&mut self, buffer: u64) {
        self.consume_save(buffer);
    }

    pub fn cancel_switch(&mut self, buffer: u64) -> Option<Session> {
        self.take_matching(|session| session.snapshot.buffer != buffer)
    }

    pub fn restore(&mut self, session: Session) -> Option<Session> {
        if session.generation == self.generation && self.active.is_none() {
            self.active = Some(session);
            None
        } else {
            Some(session)
        }
    }

    fn take_matching(&mut self, matches: impl FnOnce(&Session) -> bool) -> Option<Session> {
        if !self.active.as_ref().is_some_and(matches) {
            return None;
        }
        self.take()
    }
}
