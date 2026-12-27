use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::ui_overlay::{
    self, OverlayEvent, OverlayLine, OverlaySpan, OverlayUpdateParams,
};
use kawi_plugin_sdk::{editor_buffers_write, editor_windows, ui_message, OVERLAY_NOT_FOUND};

use super::{Session, Step, PROTOCOL_FAILED_MESSAGE};
use crate::display;
use crate::session::keys::{self, InputAction};
use crate::session::state::Paint;

const OPEN_FAILED_PREFIX: &str = "open failed: ";
const WINDOW_LOOKUP_FAILED_PREFIX: &str = "window lookup failed: ";
const FOCUS_FAILED_PREFIX: &str = "focus failed: ";
const STOP_FAILED_PREFIX: &str = "listing stop failed: ";
const NO_WINDOW_MESSAGE: &str = "the opened buffer is not shown in a window";

impl Session {
    pub(super) fn handle_overlay_event(&mut self, event: OverlayEvent) -> Step {
        match event {
            OverlayEvent::Key(event) => self.handle_action(keys::action_for(event)),
            OverlayEvent::Paste(text) => {
                let paint = self.state.handle_text(&text);
                self.after_query_paint(paint)
            }
            OverlayEvent::Closed(_) => {
                self.overlay_open = false;
                Step::Finished(self.cleanup())
            }
        }
    }

    fn handle_action(&mut self, action: InputAction) -> Step {
        match action {
            InputAction::Text(text) => {
                let paint = self.state.handle_text(&text);
                self.after_query_paint(paint)
            }
            InputAction::Backspace => {
                let paint = self.state.handle_backspace();
                self.after_query_paint(paint)
            }
            InputAction::ClearQuery => {
                let paint = self.state.handle_clear_query();
                self.after_query_paint(paint)
            }
            InputAction::Move(direction) => {
                let paint = self.state.move_selection(direction);
                self.after_paint(Some(paint))
            }
            InputAction::Accept => self.accept(),
            InputAction::Close => self.request_close(),
            InputAction::Ignore => {
                self.ensure_wait();
                Step::Continue
            }
        }
    }

    fn accept(&mut self) -> Step {
        let Some(path) = self.state.accept_target() else {
            self.ensure_wait();
            return Step::Continue;
        };
        if let Some(error) = self.stop_job() {
            return self.action_failed(STOP_FAILED_PREFIX, &error);
        }
        let buffer = match editor_buffers_write::open(&path) {
            Ok(buffer) => buffer,
            Err(error) => return self.action_failed(OPEN_FAILED_PREFIX, &error),
        };
        let windows = match editor_windows::list_windows() {
            Ok(windows) => windows,
            Err(error) => {
                return self.action_failed(WINDOW_LOOKUP_FAILED_PREFIX, &error);
            }
        };
        self.focus_buffer_window(buffer.buffer, &windows)
    }

    fn focus_buffer_window(
        &mut self,
        buffer: u64,
        windows: &[kawi_plugin_sdk::types::WindowInfo],
    ) -> Step {
        let mut inactive = None;
        for window in windows.iter().filter(|window| window.buffer == buffer) {
            if window.active {
                return self.finish_accept();
            }
            if inactive.is_none() {
                inactive = Some(window.window);
            }
        }
        let Some(window) = inactive else {
            let paint = self
                .state
                .action_notice(OPEN_FAILED_PREFIX, NO_WINDOW_MESSAGE);
            return self.after_paint(Some(paint));
        };
        if let Err(error) = editor_windows::focus(window) {
            return self.action_failed(FOCUS_FAILED_PREFIX, &error);
        }
        self.finish_accept()
    }

    fn finish_accept(&mut self) -> Step {
        Step::Finished(self.cleanup())
    }

    fn request_close(&mut self) -> Step {
        Step::Finished(self.cleanup())
    }

    fn action_failed(&mut self, prefix: &str, error: &Error) -> Step {
        let paint = self.state.action_failed(prefix, error);
        self.after_paint(Some(paint))
    }

    pub(super) fn after_query_paint(&mut self, paint: Option<Paint>) -> Step {
        let Some(paint) = paint else {
            return self.after_paint(None);
        };
        if paint.lines.is_none() || !self.state.has_filter_work() {
            return self.after_paint(Some(paint));
        }
        self.filter_results_dirty = false;
        let Some(stats) = self.state.advance_filter() else {
            return self.after_paint(Some(paint));
        };
        if stats.results_changed || !stats.has_more {
            let result = if stats.results_changed {
                self.state.results_paint()
            } else {
                self.state.completed_filter_paint()
            };
            self.published_filter_generation = Some(self.state.filter_generation());
            return self.after_paint(Some(result));
        }
        self.after_paint(Some(paint))
    }

    pub(super) fn after_paint(&mut self, paint: Option<Paint>) -> Step {
        if let Some(paint) = paint {
            if let Err(error) = self.publish(paint) {
                if let Some(step) = self.finish_closed_overlay(&error) {
                    return step;
                }
                return self.protocol_failure();
            }
        }
        self.ensure_wait();
        Step::Continue
    }

    fn finish_closed_overlay(&mut self, error: &Error) -> Option<Step> {
        if error.code != OVERLAY_NOT_FOUND {
            return None;
        }
        self.overlay_open = false;
        Some(Step::Finished(self.cleanup()))
    }

    fn publish(&mut self, paint: Paint) -> Result<(), Error> {
        let lines = paint
            .lines
            .map(|lines| lines.into_iter().map(overlay_line).collect());
        ui_overlay::update(&OverlayUpdateParams {
            overlay: self.state.overlay(),
            title: Some(paint.title),
            status: Some(paint.status),
            anchor: None,
            width: None,
            height: None,
            focus: None,
            selected: Some(paint.selected),
            scroll: Some(paint.scroll),
            lines,
        })
    }

    pub(super) fn ensure_wait(&mut self) {
        if self.overlay_open && self.wait.is_none() {
            let overlay = self.state.overlay();
            self.wait = Some(Box::pin(async move { ui_overlay::wait(overlay).await }));
        }
    }

    fn close_overlay(&mut self) -> Result<(), Error> {
        if !self.overlay_open {
            return Ok(());
        }
        match ui_overlay::close(self.state.overlay()) {
            Ok(()) => {
                self.overlay_open = false;
                Ok(())
            }
            Err(error) if error.code == OVERLAY_NOT_FOUND => {
                self.overlay_open = false;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn protocol_failure(&mut self) -> Step {
        Step::Finished(self.cleanup_and_report(PROTOCOL_FAILED_MESSAGE))
    }

    pub(super) fn cleanup_and_report(&mut self, message: &str) -> Result<(), Error> {
        let mut failure = self.cleanup().err();
        if !self.overlay_open {
            if let Err(error) = ui_message::message(&display::message(message)) {
                failure.get_or_insert(error);
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn cleanup(&mut self) -> Result<(), Error> {
        let mut failure = self.stop_job();
        self.wait = None;
        if let Err(error) = self.close_overlay() {
            failure.get_or_insert(error);
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn stop_job(&mut self) -> Option<Error> {
        let mut job = self.job.take()?;
        job.stop().err()
    }
}

fn overlay_line(text: String) -> OverlayLine {
    OverlayLine {
        spans: vec![OverlaySpan { text, style: None }],
    }
}

#[cfg(test)]
mod tests {
    use kawi_plugin_sdk::types::Error;
    use kawi_plugin_sdk::INTERNAL_ERROR;

    use super::{Session, Step};

    fn error(code: i32) -> Error {
        Error {
            code,
            message: String::new(),
            capability: None,
        }
    }

    #[test]
    fn closed_overlay_stops_without_protocol_failure() {
        let mut session = Session::new();
        session.overlay_open = true;
        let step = session
            .finish_closed_overlay(&error(kawi_plugin_sdk::OVERLAY_NOT_FOUND))
            .expect("closed overlay step");
        assert!(matches!(step, Step::Finished(Ok(()))));
        assert!(!session.overlay_open);
    }

    #[test]
    fn other_publish_errors_remain_protocol_failures() {
        let mut session = Session::new();
        assert!(session
            .finish_closed_overlay(&error(INTERNAL_ERROR))
            .is_none());
    }
}
