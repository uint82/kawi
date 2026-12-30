use crate::limits::{DEBOUNCE_MS, INITIAL_DELAY_MS};

#[derive(Default)]
pub struct TrackedState {
    active_buffer: Option<u64>,
    pending_timer: Option<u64>,
}

impl TrackedState {
    pub fn set_active(&mut self, buffer: u64) {
        self.active_buffer = Some(buffer);
    }

    pub fn on_buffer_enter(&mut self, buffer: u64) -> u32 {
        self.active_buffer = Some(buffer);
        INITIAL_DELAY_MS
    }

    pub fn on_buffer_changed(&mut self, buffer: u64) -> Option<u32> {
        match self.active_buffer {
            Some(active) if active == buffer => Some(DEBOUNCE_MS),
            Some(_) => None,
            None => Some(INITIAL_DELAY_MS),
        }
    }

    pub fn on_file_saved(&mut self, buffer: u64) -> Option<u32> {
        match self.active_buffer {
            Some(active) if active == buffer => Some(INITIAL_DELAY_MS),
            Some(_) => None,
            None => Some(INITIAL_DELAY_MS),
        }
    }

    pub fn on_buffer_closed(&mut self, buffer: u64) -> bool {
        if self.active_buffer == Some(buffer) {
            self.active_buffer = None;
            self.pending_timer = None;
            return true;
        }
        false
    }

    pub fn take_pending_timer(&mut self) -> Option<u64> {
        self.pending_timer.take()
    }

    pub fn set_pending_timer(&mut self, timer: u64) {
        self.pending_timer = Some(timer);
    }

    pub fn timer_matches(&self, timer: u64) -> bool {
        self.pending_timer == Some(timer)
    }

    pub fn timer_fired(&mut self, timer: u64) -> bool {
        if self.timer_matches(timer) {
            self.pending_timer = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TrackedState;
    use crate::limits::{DEBOUNCE_MS, INITIAL_DELAY_MS};

    #[test]
    fn an_active_buffer_debounces_edits_and_saves_immediately() {
        let mut state = TrackedState::default();
        assert_eq!(state.on_buffer_enter(7), INITIAL_DELAY_MS);
        assert_eq!(state.on_buffer_changed(7), Some(DEBOUNCE_MS));
        assert_eq!(state.on_buffer_changed(8), None);
        assert_eq!(state.on_file_saved(7), Some(INITIAL_DELAY_MS));
        assert_eq!(state.on_file_saved(8), None);
    }

    #[test]
    fn an_unknown_buffer_schedules_edits_and_ignores_other_buffer_events() {
        let mut state = TrackedState::default();
        assert_eq!(state.on_buffer_changed(4), Some(INITIAL_DELAY_MS));
        assert_eq!(state.on_file_saved(4), Some(INITIAL_DELAY_MS));
        assert_eq!(state.on_buffer_enter(4), INITIAL_DELAY_MS);
        assert_eq!(state.on_buffer_changed(8), None);
    }

    #[test]
    fn closing_the_active_buffer_clears_identity_and_timer() {
        let mut state = TrackedState::default();
        state.on_buffer_enter(3);
        state.set_pending_timer(9);
        assert!(!state.on_buffer_closed(2));
        assert!(state.on_buffer_closed(3));
        assert!(!state.timer_matches(9));
    }

    #[test]
    fn stale_timers_are_ignored_and_matching_timers_are_consumed() {
        let mut state = TrackedState::default();
        state.set_pending_timer(5);
        assert!(!state.timer_fired(4));
        assert!(state.timer_fired(5));
        assert!(!state.timer_fired(5));
    }
}
