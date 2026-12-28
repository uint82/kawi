//! Async driver for one fuzzy-finder overlay and its listing job.
//!
//! This is the only module that drives host I/O. It holds a single overlay
//! wait and one list job at a time, publishes at most one paint per slice, and
//! funnels every exit through idempotent cleanup.

mod actions;
mod job;
mod keys;
mod state;
#[cfg(test)]
mod tests;

use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::{Context, Poll};

use kawi_plugin_sdk::process_jobs::{self, OpenParams, StdinMode};
use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::ui_overlay::{self, OverlayAnchor, OverlayEvent, OverlayOpenParams};
use kawi_plugin_sdk::{error_kind, ErrorKind};

use crate::adapter::{
    self, Adapter, AdapterAction, AdapterOutcome, Framing, SpawnError, ADAPTERS, WORKSPACE_DIR,
};
use crate::display;
use job::{is_stdout, ActiveJob, JobPoll};
use state::SessionState;

type OverlayWait = Pin<Box<dyn Future<Output = Result<OverlayEvent, Error>>>>;

const MISSING_LISTER_MESSAGE: &str = "Find Files: install rg, fd, or find to list workspace files";
const LISTING_FAILED_MESSAGE: &str = "Find Files: file listing failed";
const LISTING_CANCELLED_MESSAGE: &str = "Find Files: file listing was cancelled";
const OVERLAY_FAILED_MESSAGE: &str = "Find Files: could not open the finder overlay";
const PROTOCOL_FAILED_MESSAGE: &str = "Find Files: overlay connection failed";
const LISTING_FAILED_PREFIX: &str = "listing failed: ";
const LISTING_FAILED_NOTICE: &str = "listing failed";
const LISTING_CANCELLED_NOTICE: &str = "listing cancelled";
const OVERLAY_WIDTH: u32 = 60;
const OVERLAY_HEIGHT: u32 = 12;

enum Step {
    Continue,
    OpenAdapter,
    Finished(Result<(), Error>),
}

enum OpenNext {
    Started,
    NoAdapter,
    Failed,
}

struct Session {
    state: SessionState,
    overlay_open: bool,
    wait: Option<OverlayWait>,
    job: Option<ActiveJob>,
    adapter_index: usize,
    published_filter_generation: Option<u64>,
    filter_results_dirty: bool,
}

pub async fn run() -> Result<(), Error> {
    let mut session = Session::new();
    if !session.begin().await? {
        return Ok(());
    }
    session.drive().await
}

impl Session {
    fn new() -> Self {
        Self {
            state: SessionState::new(Framing::Nul),
            overlay_open: false,
            wait: None,
            job: None,
            adapter_index: 0,
            published_filter_generation: None,
            filter_results_dirty: false,
        }
    }

    async fn begin(&mut self) -> Result<bool, Error> {
        if !self.open_or_report().await? {
            return Ok(false);
        }
        self.open_overlay()
    }

    async fn drive(&mut self) -> Result<(), Error> {
        loop {
            match poll_fn(|cx| self.poll(cx)).await {
                Step::Continue => {}
                Step::Finished(result) => return result,
                Step::OpenAdapter => {
                    if !self.open_or_report().await? {
                        return Ok(());
                    }
                }
            }
        }
    }

    async fn open_or_report(&mut self) -> Result<bool, Error> {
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
            self.state.set_adapter(adapter.framing);
            match process_jobs::open(open_params(&adapter)).await {
                Ok((id, stream, future)) => {
                    self.job = Some(ActiveJob::new(id, stream, future));
                    return OpenNext::Started;
                }
                Err(error) => {
                    let outcome = AdapterOutcome::SpawnFailed(classify_spawn_error(&error));
                    if adapter::choose_action(outcome, self.state.has_candidates())
                        != AdapterAction::TryNext
                    {
                        return OpenNext::Failed;
                    }
                }
            }
        }
        OpenNext::NoAdapter
    }

    fn open_overlay(&mut self) -> Result<bool, Error> {
        let paint = self.state.initial();
        let params = OverlayOpenParams {
            title: paint.title,
            status: Some(paint.status),
            anchor: OverlayAnchor::Center,
            width: Some(OVERLAY_WIDTH),
            height: Some(OVERLAY_HEIGHT),
            focus: true,
            selected: None,
            scroll: None,
            lines: Vec::new(),
        };
        match ui_overlay::open(&params) {
            Ok(result) => {
                self.state.attach(result.overlay, result.height);
                self.overlay_open = true;
                self.ensure_wait();
                Ok(true)
            }
            Err(_) => {
                self.cleanup_and_report(OVERLAY_FAILED_MESSAGE)?;
                Ok(false)
            }
        }
    }

    fn step_filter_paint(&mut self) -> Option<state::Paint> {
        let stats = self.state.advance_filter()?;
        if stats.results_changed {
            self.filter_results_dirty = true;
        }
        let generation = self.state.filter_generation();
        let first_publish = self.published_filter_generation != Some(generation);
        let publish_results = (first_publish && stats.results_changed)
            || (!stats.has_more && self.filter_results_dirty);
        let paint = if publish_results {
            Some(self.state.results_paint())
        } else if !stats.has_more {
            Some(self.state.completed_filter_paint())
        } else {
            None
        };
        if paint.is_some() {
            self.published_filter_generation = Some(generation);
            self.filter_results_dirty = false;
        }
        paint
    }

    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Step> {
        if let Some(step) = self.poll_overlay(cx) {
            return Poll::Ready(step);
        }
        if let Some(step) = self.poll_job(cx) {
            return Poll::Ready(step);
        }
        if self.state.has_filter_work() {
            let paint = self.step_filter_paint();
            let step = self.after_paint(paint);
            if matches!(step, Step::Continue) {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            return Poll::Ready(step);
        }
        Poll::Pending
    }

    fn poll_overlay(&mut self, cx: &mut Context<'_>) -> Option<Step> {
        let wait = self.wait.as_mut()?;
        let result = match wait.as_mut().poll(cx) {
            Poll::Ready(result) => result,
            Poll::Pending => return None,
        };
        self.wait = None;
        Some(match result {
            Ok(event) => self.handle_overlay_event(event),
            Err(_) => self.protocol_failure(),
        })
    }

    fn poll_job(&mut self, cx: &mut Context<'_>) -> Option<Step> {
        let event = self.job.as_mut()?.poll(cx);
        match event {
            JobPoll::Pending => None,
            JobPoll::Progress => Some(Step::Continue),
            JobPoll::Output(output) => {
                let paint =
                    self.state
                        .handle_output(is_stdout(&output), &output.data, output.truncated);
                Some(self.after_paint(paint))
            }
            JobPoll::StreamEnded => {
                let paint = self.state.finish_stream();
                Some(self.after_paint(paint))
            }
            JobPoll::Finished => Some(self.finish_job()),
        }
    }

    fn finish_job(&mut self) -> Step {
        let Some(job) = self.job.take() else {
            return Step::Continue;
        };
        let outcome = job.outcome();
        let notice = job
            .terminal_error()
            .map(|error| display::notice(LISTING_FAILED_PREFIX, &error.message));
        drop(job);
        let action = adapter::choose_action(outcome, self.state.has_candidates());
        self.apply_job_action(action, notice)
    }

    fn apply_job_action(&mut self, action: AdapterAction, notice: Option<String>) -> Step {
        match action {
            AdapterAction::Finish => {
                let paint = self.state.mark_complete();
                self.after_paint(Some(paint))
            }
            AdapterAction::TryNext => Step::OpenAdapter,
            AdapterAction::StopFailure if self.state.has_candidates() => {
                let notice = notice.unwrap_or_else(|| LISTING_FAILED_NOTICE.to_string());
                let paint = self.state.mark_incomplete(Some(notice));
                self.after_paint(Some(paint))
            }
            AdapterAction::StopFailure => {
                Step::Finished(self.cleanup_and_report(LISTING_FAILED_MESSAGE))
            }
            AdapterAction::StopCancelled if self.state.has_candidates() => {
                let paint = self
                    .state
                    .mark_incomplete(Some(LISTING_CANCELLED_NOTICE.to_string()));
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
