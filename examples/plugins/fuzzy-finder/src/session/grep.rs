use std::task::{Context, Poll};

use kawi_plugin_sdk::process_jobs::{self, OpenParams, StdinMode};

use super::{PendingSearch, Session, Step, SEARCH_FAILED_PREFIX, SEARCH_STOP_FAILED_PREFIX};
use crate::adapter::{AdapterOutcome, WORKSPACE_DIR};
use crate::session::job::ActiveJob;
use crate::session::state::Paint;

const SEARCH_CANCELLED_NOTICE: &str = "search cancelled";
const SEARCH_FAILED_NOTICE: &str = "search failed";
const SEARCH_INVALID_NOTICE: &str = "search output invalid";
const SEARCH_STATUS_MISSING: &str = "search exited without a status";
const RG_COMMAND: &str = "rg";
const RG_FIELD_SEPARATOR: &str = "--field-match-separator=\\x00";

impl Session {
    pub(super) fn poll_search(&mut self, cx: &mut Context<'_>) -> Option<Step> {
        let pending = self.search_start.as_mut()?;
        let ready = match pending.future.as_mut().poll(cx) {
            Poll::Ready(result) => result,
            Poll::Pending => return None,
        };
        let generation = pending.generation;
        self.search_start = None;
        let current = self.state.grep().map(|state| state.generation());
        if current != Some(generation) {
            drop(ready);
            let paint = self.sync_grep_search(None);
            return Some(self.after_paint(paint));
        }
        match ready {
            Ok(job) => {
                self.job = Some(job);
                self.job_generation = Some(generation);
                Some(Step::Continue)
            }
            Err(error) => {
                let paint = self
                    .state
                    .grep_mut()
                    .map(|state| state.search_failed(SEARCH_FAILED_PREFIX, &error));
                Some(self.after_paint(paint))
            }
        }
    }

    pub(super) fn sync_grep_search(&mut self, paint: Option<Paint>) -> Option<Paint> {
        let Some(state) = self.state.grep() else {
            return paint;
        };
        let current = state.generation();
        if self.job.is_some() && self.job_generation != Some(current) {
            self.job_generation = None;
            if let Some(error) = self.stop_job() {
                return self
                    .state
                    .grep_mut()
                    .map(|state| state.search_failed(SEARCH_STOP_FAILED_PREFIX, &error));
            }
        }
        if self.search_start.is_some() || self.job_generation == Some(current) {
            return paint;
        }
        let Some(state) = self.state.grep() else {
            return paint;
        };
        if !state.wants_search() {
            return paint;
        }
        let query = state.query_text().to_string();
        let params = grep_open_params(&query);
        let future = Box::pin(async move {
            process_jobs::open(params)
                .await
                .map(|(id, stream, future)| ActiveJob::new(id, stream, future))
        });
        self.search_start = Some(PendingSearch {
            generation: current,
            future,
        });
        paint
    }

    pub(super) fn finish_grep_job(&mut self) -> Step {
        let Some(job) = self.job.take() else {
            return Step::Continue;
        };
        self.job_generation = None;
        let outcome = job.outcome();
        let exit_code = job.exit_code();
        let terminal_error = job.terminal_error().map(|error| error.message.clone());
        drop(job);
        let Some(state) = self.state.grep_mut() else {
            return Step::Continue;
        };
        let malformed = state.parser_flags().malformed;
        let paint = if malformed {
            state.mark_incomplete(Some(SEARCH_INVALID_NOTICE.to_string()))
        } else {
            finish_paint(state, outcome, exit_code, terminal_error)
        };
        self.after_paint(Some(paint))
    }
}

fn finish_paint(
    state: &mut crate::grep::GrepState,
    outcome: AdapterOutcome,
    exit_code: Option<i32>,
    terminal_error: Option<String>,
) -> crate::session::state::Paint {
    match outcome {
        AdapterOutcome::Exited { success: true } => state.mark_complete(),
        AdapterOutcome::Exited { .. } if exit_code == Some(1) => state.mark_complete(),
        AdapterOutcome::Cancelled => {
            state.mark_incomplete(Some(SEARCH_CANCELLED_NOTICE.to_string()))
        }
        AdapterOutcome::Exited { .. } => {
            let detail = exit_code
                .map(|code| format!("rg exited with status {code}"))
                .unwrap_or_else(|| SEARCH_STATUS_MISSING.to_string());
            state.search_notice(SEARCH_FAILED_PREFIX, &detail)
        }
        AdapterOutcome::IntermediateFailure | AdapterOutcome::SpawnFailed(_) => {
            if let Some(message) = terminal_error {
                state.search_notice(SEARCH_FAILED_PREFIX, &message)
            } else {
                state.mark_incomplete(Some(SEARCH_FAILED_NOTICE.to_string()))
            }
        }
    }
}

fn grep_open_params(pattern: &str) -> OpenParams {
    OpenParams {
        command: RG_COMMAND.to_string(),
        args: vec![
            "--null".to_string(),
            "--line-number".to_string(),
            "--column".to_string(),
            "--no-heading".to_string(),
            "--color".to_string(),
            "never".to_string(),
            "--with-filename".to_string(),
            RG_FIELD_SEPARATOR.to_string(),
            "--".to_string(),
            pattern.to_string(),
        ],
        cwd: Some(WORKSPACE_DIR.to_string()),
        env: Vec::new(),
        stdin: StdinMode::Null,
    }
}
