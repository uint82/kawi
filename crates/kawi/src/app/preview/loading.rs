use std::time::{Duration, Instant};

// Faster previews finish inside this window; showing the placeholder sooner
// just flashes it between selections.
pub(super) const LOADING_DELAY: Duration = Duration::from_millis(200);

#[derive(Default)]
pub(super) struct PreviewLoading {
    visible: bool,
    reveal_at: Option<Instant>,
}

impl PreviewLoading {
    pub(super) fn schedule(&mut self, now: Instant) {
        self.visible = false;
        self.reveal_at = Some(now.checked_add(LOADING_DELAY).unwrap_or(now));
    }

    pub(super) fn finish(&mut self) {
        self.visible = false;
        self.reveal_at = None;
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.reveal_at
    }

    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let Some(reveal_at) = self.reveal_at else {
            return false;
        };
        if now < reveal_at {
            return false;
        }
        self.reveal_at = None;
        self.visible = true;
        true
    }

    pub(super) fn is_visible(&self) -> bool {
        self.visible
    }

    #[cfg(test)]
    pub(super) fn show(&mut self) {
        self.visible = true;
        self.reveal_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ropey::Rope;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    use crate::app::preview::{preview_menu, PreviewState};

    #[test]
    fn the_placeholder_waits_for_the_delay_before_showing() {
        let mut loading = PreviewLoading::default();
        let now = Instant::now();
        loading.schedule(now);
        assert!(!loading.tick(now + LOADING_DELAY - Duration::from_millis(1)));
        assert!(!loading.is_visible());
    }

    #[test]
    fn the_placeholder_shows_when_the_delay_elapses() {
        let mut loading = PreviewLoading::default();
        let now = Instant::now();
        loading.schedule(now);
        assert!(loading.tick(now + LOADING_DELAY));
        assert!(loading.is_visible());
    }

    #[test]
    fn finishing_before_the_delay_cancels_the_placeholder() {
        let mut loading = PreviewLoading::default();
        let now = Instant::now();
        loading.schedule(now);
        loading.finish();
        assert!(!loading.tick(now + LOADING_DELAY));
        assert!(!loading.is_visible());
    }

    #[test]
    fn finishing_hides_a_visible_placeholder() {
        let mut loading = PreviewLoading::default();
        let now = Instant::now();
        loading.schedule(now);
        assert!(loading.tick(now + LOADING_DELAY));
        loading.finish();
        assert!(!loading.is_visible());
    }

    #[test]
    fn rescheduling_restarts_the_placeholder_delay() {
        let mut loading = PreviewLoading::default();
        let now = Instant::now();
        loading.schedule(now);
        assert!(loading.tick(now + LOADING_DELAY));
        loading.schedule(now + LOADING_DELAY);
        assert!(!loading.is_visible());
        assert!(!loading.tick(now + LOADING_DELAY + Duration::from_millis(1)));
        assert!(loading.tick(now + LOADING_DELAY + LOADING_DELAY));
    }

    #[test]
    fn the_loading_deadline_wakes_the_preview_before_the_result() {
        let (wake, _) = mpsc::channel();
        let mut state = PreviewState::new(PathBuf::new(), wake);
        let now = Instant::now();
        state.schedule(
            Path::new("slow.txt"),
            Some(Rope::from_str("text\n")),
            0,
            now,
        );
        state.tick(now + crate::app::preview::state::PREVIEW_DEBOUNCE);
        assert_eq!(state.deadline(), Some(now + LOADING_DELAY));
    }

    #[test]
    fn a_slow_preview_shows_the_loading_placeholder_after_the_delay() {
        let (wake, _) = mpsc::channel();
        let mut state = PreviewState::new(PathBuf::new(), wake);
        let now = Instant::now();
        state.schedule(
            Path::new("slow.txt"),
            Some(Rope::from_str("text\n")),
            0,
            now,
        );
        assert!(preview_menu(&state, 8, false).is_none());
        assert!(state.tick(now + LOADING_DELAY));
        let menu = preview_menu(&state, 8, false).expect("menu");
        assert_eq!(menu.title, "Loading preview...");
    }

    #[test]
    fn a_fast_preview_never_shows_the_loading_placeholder() {
        let (wake, _) = mpsc::channel();
        let mut state = PreviewState::new(PathBuf::new(), wake);
        let now = Instant::now();
        state.schedule(
            Path::new("fast.txt"),
            Some(Rope::from_str("fast\n")),
            0,
            now,
        );
        state.tick(now + crate::app::preview::state::PREVIEW_DEBOUNCE);
        wait_for_preview(&mut state);
        assert!(!state.tick(now + LOADING_DELAY));
        let menu = preview_menu(&state, 8, false).expect("menu");
        assert_eq!(menu.title, "fast.txt");
    }

    #[test]
    fn clearing_the_preview_cancels_the_loading_placeholder() {
        let (wake, _) = mpsc::channel();
        let mut state = PreviewState::new(PathBuf::new(), wake);
        let now = Instant::now();
        state.schedule(Path::new("slow.txt"), None, 0, now);
        state.clear();
        assert!(state.deadline().is_none());
        assert!(!state.tick(now + LOADING_DELAY));
        assert!(preview_menu(&state, 8, false).is_none());
    }

    fn wait_for_preview(state: &mut PreviewState) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            state.poll(Instant::now());
            if !state.lines().is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("preview did not load");
    }
}
