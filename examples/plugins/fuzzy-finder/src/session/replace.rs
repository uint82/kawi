//! Replacement workflow for the grep overlay.
//!
//! The plan is frozen before the prompt opens, then the search job and overlay
//! are closed so results cannot change underneath the dialog. Once the
//! replacement future starts, the session polls it until it produces the final
//! summary message.

use std::task::{Context, Poll};

use crate::replace::{run_replacement, ReplaceScope, ReplacementPlan};

use super::{Session, Step, SEARCH_STOP_FAILED_PREFIX};

const CLOSE_FAILED_PREFIX: &str = "overlay close failed: ";
const UNAVAILABLE_PREFIX: &str = "replace unavailable: ";

impl Session {
    pub(super) fn start_replace(&mut self, scope: ReplaceScope) -> Step {
        if !self.state.is_grep() {
            self.ensure_wait();
            return Step::Continue;
        }
        let plan = match self.replacement_plan(scope) {
            Ok(plan) => plan,
            Err(StartError::Unavailable(reason)) => {
                let paint = self
                    .state
                    .grep_mut()
                    .map(|state| state.action_notice(UNAVAILABLE_PREFIX, reason));
                return self.after_paint(paint);
            }
            Err(StartError::NoTarget) => {
                self.ensure_wait();
                return Step::Continue;
            }
        };
        if let Some(error) = self.stop_job() {
            return self.action_failed(SEARCH_STOP_FAILED_PREFIX, &error);
        }
        self.job_generation = None;
        self.search_start = None;
        self.wait = None;
        if let Err(error) = self.close_overlay() {
            return self.action_failed(CLOSE_FAILED_PREFIX, &error);
        }
        // The overlay is closed and the job stopped before any dialog opens.
        self.replace = Some(Box::pin(run_replacement(plan)));
        Step::Continue
    }

    pub(super) fn poll_replace(&mut self, cx: &mut Context<'_>) -> Poll<Step> {
        let Some(future) = self.replace.as_mut() else {
            return Poll::Pending;
        };
        let message = match future.as_mut().poll(cx) {
            Poll::Ready(message) => message,
            Poll::Pending => return Poll::Pending,
        };
        self.replace = None;
        let result = if message.is_empty() {
            self.cleanup()
        } else {
            self.cleanup_and_report(&message)
        };
        Poll::Ready(Step::Finished(result))
    }

    fn replacement_plan(&self, scope: ReplaceScope) -> Result<ReplacementPlan, StartError> {
        let Some(state) = self.state.grep() else {
            return Err(StartError::NoTarget);
        };
        if scope == ReplaceScope::All {
            if let Some(reason) = state.replace_all_block_reason() {
                return Err(StartError::Unavailable(reason));
            }
        }
        let targets = match scope {
            ReplaceScope::All => state.all_targets(),
            ReplaceScope::Selected if state.has_marks() => state.marked_targets(),
            ReplaceScope::Selected => state.accept_target().into_iter().collect(),
        };
        if targets.is_empty() {
            return Err(StartError::NoTarget);
        }
        Ok(ReplacementPlan::new(
            scope,
            state.query_text().to_string(),
            targets,
        ))
    }
}

enum StartError {
    NoTarget,
    Unavailable(&'static str),
}
