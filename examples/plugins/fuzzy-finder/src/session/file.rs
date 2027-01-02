use kawi_plugin_sdk::process_jobs::{self, OpenParams, StdinMode};
use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{error_kind, ErrorKind};

use super::{Session, Step};
use crate::adapter::{
    self, Adapter, AdapterAction, AdapterOutcome, SpawnError, ADAPTERS, WORKSPACE_DIR,
};
use crate::display;
use crate::session::job::ActiveJob;
use crate::session::state;

const MISSING_LISTER_MESSAGE: &str = "Find Files: install rg, fd, or find to list workspace files";
const LISTING_FAILED_MESSAGE: &str = "Find Files: file listing failed";
const LISTING_CANCELLED_MESSAGE: &str = "Find Files: file listing was cancelled";
const LISTING_FAILED_PREFIX: &str = "listing failed: ";
const LISTING_FAILED_NOTICE: &str = "listing failed";
const LISTING_CANCELLED_NOTICE: &str = "listing cancelled";

enum OpenNext {
    Started,
    NoAdapter,
    Failed,
}

impl Session {
    pub(super) async fn open_or_report(&mut self) -> Result<bool, Error> {
        match self.open_next().await {
            OpenNext::Started => Ok(true),
            OpenNext::NoAdapter => {
                self.cleanup_and_report(MISSING_LISTER_MESSAGE)?;
                Ok(false)
            }
            OpenNext::Failed => {
                self.cleanup_and_report(LISTING_FAILED_MESSAGE)?;
                Ok(false)
            }
        }
    }

    async fn open_next(&mut self) -> OpenNext {
        while let Some(&adapter) = ADAPTERS.get(self.adapter_index) {
            self.adapter_index += 1;
            let Some(state) = self.state.files_mut() else {
                return OpenNext::Failed;
            };
            state.set_adapter(adapter.framing);
            match process_jobs::open(open_params(&adapter)).await {
                Ok((id, stream, future)) => {
                    self.job = Some(ActiveJob::new(id, stream, future));
                    return OpenNext::Started;
                }
                Err(error) => {
                    let outcome = AdapterOutcome::SpawnFailed(classify_spawn_error(&error));
                    let Some(state) = self.state.files() else {
                        return OpenNext::Failed;
                    };
                    if adapter::choose_action(outcome, state.has_candidates())
                        != AdapterAction::TryNext
                    {
                        return OpenNext::Failed;
                    }
                }
            }
        }
        OpenNext::NoAdapter
    }

    pub(super) fn step_filter_paint(&mut self) -> Option<state::Paint> {
        let Some(state) = self.state.files_mut() else {
            return None;
        };
        let stats = state.advance_filter()?;
        if stats.results_changed {
            self.filter_results_dirty = true;
        }
        let generation = state.filter_generation();
        let first_publish = self.published_filter_generation != Some(generation);
        let publish_results = (first_publish && stats.results_changed)
            || (!stats.has_more && self.filter_results_dirty);
        let paint = if publish_results {
            Some(state.results_paint())
        } else if !stats.has_more {
            Some(state.completed_filter_paint())
        } else {
            None
        };
        if paint.is_some() {
            self.published_filter_generation = Some(generation);
            self.filter_results_dirty = false;
        }
        paint
    }

    pub(super) fn finish_file_job(&mut self) -> Step {
        let Some(job) = self.job.take() else {
            return Step::Continue;
        };
        self.job_generation = None;
        let outcome = job.outcome();
        let notice = job
            .terminal_error()
            .map(|error| display::notice(LISTING_FAILED_PREFIX, &error.message));
        drop(job);
        let Some(state) = self.state.files() else {
            return Step::Continue;
        };
        let action = adapter::choose_action(outcome, state.has_candidates());
        self.apply_job_action(action, notice)
    }

    fn apply_job_action(&mut self, action: AdapterAction, notice: Option<String>) -> Step {
        let Some(state) = self.state.files_mut() else {
            return Step::Continue;
        };
        match action {
            AdapterAction::Finish => {
                let paint = state.mark_complete();
                self.after_paint(Some(paint))
            }
            AdapterAction::TryNext => Step::OpenAdapter,
            AdapterAction::StopFailure if state.has_candidates() => {
                let notice = notice.unwrap_or_else(|| LISTING_FAILED_NOTICE.to_string());
                let paint = state.mark_incomplete(Some(notice));
                self.after_paint(Some(paint))
            }
            AdapterAction::StopFailure => {
                Step::Finished(self.cleanup_and_report(LISTING_FAILED_MESSAGE))
            }
            AdapterAction::StopCancelled if state.has_candidates() => {
                let paint = state.mark_incomplete(Some(LISTING_CANCELLED_NOTICE.to_string()));
                self.after_paint(Some(paint))
            }
            AdapterAction::StopCancelled => {
                Step::Finished(self.cleanup_and_report(LISTING_CANCELLED_MESSAGE))
            }
        }
    }
}

fn open_params(adapter: &Adapter) -> OpenParams {
    OpenParams {
        command: adapter.command.to_string(),
        args: adapter.args.iter().map(|arg| (*arg).to_string()).collect(),
        cwd: Some(WORKSPACE_DIR.to_string()),
        env: Vec::new(),
        stdin: StdinMode::Null,
    }
}

fn classify_spawn_error(error: &Error) -> SpawnError {
    match error_kind(error) {
        ErrorKind::InvalidParams => SpawnError::InvalidParams,
        ErrorKind::CapabilityDenied => SpawnError::CapabilityDenied,
        ErrorKind::JobLimit => SpawnError::JobLimit,
        _ => SpawnError::Other,
    }
}
