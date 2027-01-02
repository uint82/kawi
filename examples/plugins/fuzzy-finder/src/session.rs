//! Async driver for one fuzzy-finder overlay and its search job.
//!
//! This is the only module that drives host I/O. It holds a single overlay
//! wait, a pending search start, and one job at a time, publishes at most one
//! paint per slice, and funnels every exit through idempotent cleanup.

mod accept;
mod actions;
mod file;
mod grep;
mod job;
mod keys;
mod mode;
mod replace;
mod state;
pub use state::{MoveDirection, Paint};
#[cfg(test)]
mod tests;

use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::{Context, Poll};

use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::ui_overlay::{self, OverlayAnchor, OverlayOpenParams};

use crate::replace::ReplaceFuture;
use crate::session::mode::{Mode, ModeState};
use job::{is_stdout, ActiveJob, JobPoll};

type OverlayWait = Pin<Box<dyn Future<Output = Result<ui_overlay::OverlayEvent, Error>>>>;
type SearchFuture = Pin<Box<dyn Future<Output = Result<ActiveJob, Error>>>>;

const OVERLAY_FAILED_MESSAGE: &str = "Find Files: could not open the finder overlay";
const PROTOCOL_FAILED_MESSAGE: &str = "Find Files: overlay connection failed";
const GREP_OPEN_FAILED_MESSAGE: &str = "Grep: could not open the finder overlay";
const GREP_PROTOCOL_FAILED_MESSAGE: &str = "Grep: overlay connection failed";
pub(super) const SEARCH_FAILED_PREFIX: &str = "search failed: ";
pub(super) const SEARCH_STOP_FAILED_PREFIX: &str = "search stop failed: ";
const OVERLAY_WIDTH: u32 = 60;
const OVERLAY_HEIGHT: u32 = 12;

pub(super) enum Step {
    Continue,
    OpenAdapter,
    Finished(Result<(), Error>),
}

struct PendingSearch {
    generation: u64,
    future: SearchFuture,
}

pub(super) struct Session {
    pub(super) state: ModeState,
    pub(super) overlay_open: bool,
    pub(super) wait: Option<OverlayWait>,
    pub(super) job: Option<ActiveJob>,
    pub(super) job_generation: Option<u64>,
    search_start: Option<PendingSearch>,
    pub(super) adapter_index: usize,
    pub(super) published_filter_generation: Option<u64>,
    pub(super) filter_results_dirty: bool,
    replace: Option<ReplaceFuture>,
}

pub async fn run() -> Result<(), Error> {
    run_mode(Mode::Files).await
}

pub async fn run_grep() -> Result<(), Error> {
    run_mode(Mode::Grep).await
}

async fn run_mode(mode: Mode) -> Result<(), Error> {
    let mut session = Session::with_mode(mode);
    if !session.begin().await? {
        return Ok(());
    }
    session.drive().await
}

impl Session {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_mode(Mode::Files)
    }

    fn with_mode(mode: Mode) -> Self {
        Self {
            state: ModeState::new(mode),
            overlay_open: false,
            wait: None,
            job: None,
            job_generation: None,
            search_start: None,
            adapter_index: 0,
            published_filter_generation: None,
            filter_results_dirty: false,
            replace: None,
        }
    }

    async fn begin(&mut self) -> Result<bool, Error> {
        if !self.state.is_grep() && !self.open_or_report().await? {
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
                let message = if self.state.is_grep() {
                    GREP_OPEN_FAILED_MESSAGE
                } else {
                    OVERLAY_FAILED_MESSAGE
                };
                self.cleanup_and_report(message)?;
                Ok(false)
            }
        }
    }

    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Step> {
        if let Some(step) = self.poll_overlay(cx) {
            return Poll::Ready(step);
        }
        if let Some(step) = self.poll_search(cx) {
            return Poll::Ready(step);
        }
        if let Some(step) = self.poll_job(cx) {
            return Poll::Ready(step);
        }
        if self.replace.is_some() {
            return self.poll_replace(cx);
        }
        if !self.state.is_grep()
            && self
                .state
                .files()
                .is_some_and(|state| state.has_filter_work())
        {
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
        if self.state.is_grep() {
            self.finish_grep_job()
        } else {
            self.finish_file_job()
        }
    }
}
