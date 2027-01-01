use crate::config::Settings;
use crate::eligibility::BufferSnapshot;
use crate::job::ActiveJob;

pub struct Session {
    pub job: ActiveJob,
    pub timer: u64,
    pub snapshot: BufferSnapshot,
    pub settings: Settings,
    pub retries: u8,
    generation: u64,
}

pub struct RuntimeState {
    active: Option<Session>,
    generation: u64,
}

impl RuntimeState {
    pub const fn new() -> Self {
        Self {
            active: None,
            generation: 0,
        }
    }

    pub fn attach(
        &mut self,
        snapshot: BufferSnapshot,
        job: ActiveJob,
        timer: u64,
        settings: Settings,
        retries: u8,
    ) {
        self.generation = self.generation.wrapping_add(1);
        self.active = Some(Session {
            job,
            timer,
            snapshot,
            settings,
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
