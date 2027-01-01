use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{editor_execute, editor_schedule, ui_message};

use super::{cancel_active, cancel_timer, finish, lock_runtime, record_error};
use crate::apply::{self, Outcome};
use crate::config::{self, Settings};
use crate::eligibility::{self, BufferSnapshot, Decision};
use crate::job::{ActiveJob, StartFailure};
use crate::report;
use crate::state::{FormatRequest, Origin, Session};

const FILE_SAVE_COMMAND: &str = "file.save";
const MAX_STALE_RETRIES: u8 = 2;

pub(super) fn format_buffer() -> Result<(), Error> {
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) => snapshot,
        Decision::Ineligible(reason) => return ui_message::message(reason.message()),
    };
    let settings = config::load()?;
    begin(snapshot, settings, Origin::Manual)
}

pub(super) fn format_after_save(buffer: u64) -> Result<(), Error> {
    let Some(settings) = config::load_after_save()? else {
        return Ok(());
    };
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) if snapshot.buffer == buffer => snapshot,
        _ => return Ok(()),
    };
    begin(snapshot, settings, Origin::AfterSave)
}

fn begin(snapshot: BufferSnapshot, settings: Settings, origin: Origin) -> Result<(), Error> {
    cancel_active()?;
    start_format(FormatRequest::new(snapshot, settings, origin))
}

fn start_format(request: FormatRequest) -> Result<(), Error> {
    let timer = editor_schedule::after(request.settings.timeout_ms, None)?;
    let mut job = match ActiveJob::start(&request.settings) {
        Ok(job) => job,
        Err(failure) => {
            let message = match failure {
                StartFailure::Denied => report::START_DENIED,
                StartFailure::Failed => report::START_FAILED,
            };
            let mut failure = None;
            record_error(&mut failure, cancel_timer(timer));
            record_error(&mut failure, ui_message::message(message));
            return finish(failure);
        }
    };
    job.transfer_input(&request.snapshot.text);
    lock_runtime().attach(request, job, timer);
    Ok(())
}

pub(super) fn complete_success(session: Session, formatted: String) -> Result<(), Error> {
    let mut failure = None;
    record_error(&mut failure, cancel_timer(session.timer));
    match apply::active_matches(&session.snapshot) {
        Ok(true) => {}
        Ok(false) => return finish(failure),
        Err(error) => {
            failure.get_or_insert(error);
            return finish(failure);
        }
    }
    let outcome = apply::apply_formatted(&session.snapshot, &formatted);
    record_error(&mut failure, handle_outcome(session, outcome));
    finish(failure)
}

fn handle_outcome(session: Session, outcome: Outcome) -> Result<(), Error> {
    match outcome {
        Outcome::Applied if session.origin == Origin::AfterSave => {
            save_after_apply(session.snapshot.buffer)
        }
        Outcome::Applied | Outcome::Unchanged => Ok(()),
        // An automatic conflict means the buffer changed after saving. Retrying
        // could format and save text the user has not seen yet.
        Outcome::Conflict if session.origin == Origin::AfterSave => Ok(()),
        Outcome::Conflict if session.retries < MAX_STALE_RETRIES => rerun(session),
        Outcome::Conflict => ui_message::message(report::BUFFER_CHANGED),
        Outcome::Failed => ui_message::message(report::APPLY_FAILED),
    }
}

fn save_after_apply(buffer: u64) -> Result<(), Error> {
    lock_runtime().expect_save(buffer);
    match editor_execute::execute(FILE_SAVE_COMMAND) {
        Ok(()) => Ok(()),
        Err(_) => {
            lock_runtime().clear_save(buffer);
            ui_message::message(report::SAVE_FAILED)
        }
    }
}

fn rerun(session: Session) -> Result<(), Error> {
    let buffer = session.snapshot.buffer;
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) if snapshot.buffer == buffer => snapshot,
        _ => return Ok(()),
    };
    start_format(FormatRequest {
        snapshot,
        settings: session.settings,
        origin: session.origin,
        retries: session.retries + 1,
    })
}
