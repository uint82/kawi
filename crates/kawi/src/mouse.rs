use std::time::{Duration, Instant};

use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
pub const WHEEL_LINES: isize = 3;
pub const WHEEL_COLUMNS: isize = 6;
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Tracks clicks on the same target within the double-click window.
/// A completed double click clears the tracker, so the next click starts a new pair.
pub struct DoubleClick<T> {
    last: Option<(Instant, T)>,
}

impl<T> Default for DoubleClick<T> {
    fn default() -> Self {
        Self { last: None }
    }
}

impl<T: PartialEq> DoubleClick<T> {
    pub fn register(&mut self, target: T, now: Instant) -> bool {
        let is_double = self.last.as_ref().is_some_and(|(last, previous)| {
            previous == &target && now.duration_since(*last) <= DOUBLE_CLICK
        });
        self.last = if is_double { None } else { Some((now, target)) };
        is_double
    }

    pub fn reset(&mut self) {
        self.last = None;
    }
}

pub fn wheel_delta(event: &MouseEvent) -> Option<isize> {
    match event.kind {
        MouseEventKind::ScrollUp => Some(-WHEEL_LINES),
        MouseEventKind::ScrollDown => Some(WHEEL_LINES),
        _ => None,
    }
}

pub fn horizontal_wheel_delta(event: &MouseEvent) -> Option<isize> {
    match event.kind {
        MouseEventKind::ScrollLeft => Some(-WHEEL_COLUMNS),
        MouseEventKind::ScrollRight => Some(WHEEL_COLUMNS),
        _ => None,
    }
}

pub fn horizontal_wheel_page(event: &MouseEvent) -> bool {
    event
        .modifiers
        .intersects(KeyModifiers::SHIFT | KeyModifiers::CONTROL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::MouseButton;

    fn event(kind: MouseEventKind) -> MouseEvent {
        MouseEvent {
            kind,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn vertical_wheel_delta_is_directional() {
        assert_eq!(
            wheel_delta(&event(MouseEventKind::ScrollUp)),
            Some(-WHEEL_LINES)
        );
        assert_eq!(
            wheel_delta(&event(MouseEventKind::ScrollDown)),
            Some(WHEEL_LINES)
        );
    }

    #[test]
    fn horizontal_wheel_delta_is_directional() {
        assert_eq!(
            horizontal_wheel_delta(&event(MouseEventKind::ScrollLeft)),
            Some(-WHEEL_COLUMNS)
        );
        assert_eq!(
            horizontal_wheel_delta(&event(MouseEventKind::ScrollRight)),
            Some(WHEEL_COLUMNS)
        );
    }

    #[test]
    fn shift_or_control_makes_a_horizontal_wheel_page() {
        for modifiers in [KeyModifiers::SHIFT, KeyModifiers::CONTROL] {
            let mut wheel = event(MouseEventKind::ScrollRight);
            wheel.modifiers = modifiers;
            assert!(horizontal_wheel_page(&wheel));
        }
        assert!(!horizontal_wheel_page(&event(MouseEventKind::ScrollRight)));
    }

    #[test]
    fn same_target_within_threshold_is_a_double_click() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("row", now);
        assert!(tracker.register("row", now + DOUBLE_CLICK - Duration::from_millis(1)));
    }

    #[test]
    fn click_at_the_threshold_is_a_double_click() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("row", now);
        assert!(tracker.register("row", now + DOUBLE_CLICK));
    }

    #[test]
    fn different_target_is_not_a_double_click() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("first", now);
        assert!(!tracker.register("second", now + Duration::from_millis(100)));
    }

    #[test]
    fn different_target_becomes_the_next_double_click_target() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("first", now);
        tracker.register("second", now + Duration::from_millis(100));
        assert!(tracker.register("second", now + Duration::from_millis(200)));
    }

    #[test]
    fn click_after_threshold_is_not_a_double_click() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("row", now);
        assert!(!tracker.register("row", now + DOUBLE_CLICK + Duration::from_millis(1)));
    }

    #[test]
    fn double_click_resets_the_tracker() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("row", now);
        assert!(tracker.register("row", now + Duration::from_millis(100)));
        assert!(!tracker.register("row", now + Duration::from_millis(200)));
    }

    #[test]
    fn reset_clears_the_pending_click() {
        let mut tracker = DoubleClick::default();
        let now = Instant::now();
        tracker.register("row", now);
        tracker.reset();
        assert!(!tracker.register("row", now + Duration::from_millis(100)));
    }

    #[test]
    fn other_mouse_events_do_not_scroll() {
        assert_eq!(
            wheel_delta(&event(MouseEventKind::Down(MouseButton::Left))),
            None
        );
        assert_eq!(
            horizontal_wheel_delta(&event(MouseEventKind::Down(MouseButton::Left))),
            None
        );
    }
}
