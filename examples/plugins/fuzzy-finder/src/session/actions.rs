use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::ui_overlay::{
    self, OverlayEvent, OverlayLine, OverlaySpan, OverlayUpdateParams,
};
use kawi_plugin_sdk::{ui_message, OVERLAY_NOT_FOUND};

use super::{Session, Step, GREP_PROTOCOL_FAILED_MESSAGE, PROTOCOL_FAILED_MESSAGE};
use crate::display;
use crate::replace::ReplaceScope;
use crate::session::keys::{self, InputAction};
use crate::session::state::Paint;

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
            InputAction::ToggleMark => self.toggle_mark(),
            InputAction::Replace => self.start_replace(ReplaceScope::Selected),
            InputAction::ReplaceAll => self.start_replace(ReplaceScope::All),
            InputAction::Accept => self.accept(),
            InputAction::Close => self.request_close(),
            InputAction::Ignore => {
                self.ensure_wait();
                Step::Continue
            }
        }
    }

    fn toggle_mark(&mut self) -> Step {
        let paint = self.state.grep_mut().and_then(|state| state.toggle_mark());
        if paint.is_none() {
            self.ensure_wait();
            return Step::Continue;
        }
        self.after_paint(paint)
    }

    fn request_close(&mut self) -> Step {
        Step::Finished(self.cleanup())
    }

    pub(super) fn stop_job(&mut self) -> Option<Error> {
        let mut job = self.job.take()?;
        job.stop().err()
    }

    pub(super) fn after_query_paint(&mut self, paint: Option<Paint>) -> Step {
        if self.state.is_grep() {
            let paint = self.sync_grep_search(paint);
            return self.after_paint(paint);
        }
        let Some(paint) = paint else {
            return self.after_paint(None);
        };
        let Some(state) = self.state.files_mut() else {
            return self.after_paint(None);
        };
        if paint.lines.is_none() || !state.has_filter_work() {
            return self.after_paint(Some(paint));
        }
        self.filter_results_dirty = false;
        let Some(stats) = state.advance_filter() else {
            return self.after_paint(Some(paint));
        };
        if stats.results_changed || !stats.has_more {
            let result = if stats.results_changed {
                state.results_paint()
            } else {
                state.completed_filter_paint()
            };
            self.published_filter_generation = Some(state.filter_generation());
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

    pub(super) fn close_overlay(&mut self) -> Result<(), Error> {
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
        let message = if self.state.is_grep() {
            GREP_PROTOCOL_FAILED_MESSAGE
        } else {
            PROTOCOL_FAILED_MESSAGE
        };
        Step::Finished(self.cleanup_and_report(message))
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
        self.job_generation = None;
        self.search_start = None;
        self.wait = None;
        self.replace = None;
        if let Err(error) = self.close_overlay() {
            failure.get_or_insert(error);
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn action_failed(&mut self, prefix: &str, error: &Error) -> Step {
        let paint = if let Some(state) = self.state.grep_mut() {
            state.action_failed(prefix, error)
        } else if let Some(state) = self.state.files_mut() {
            state.action_failed(prefix, error)
        } else {
            return Step::Continue;
        };
        self.after_paint(Some(paint))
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
