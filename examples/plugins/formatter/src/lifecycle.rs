use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{editor_schedule, ui_message};

use super::{cancel_active, cancel_timer, finish, lock_runtime, record_error};
use crate::apply::{self, Outcome};
use crate::config::{self, Settings};
use crate::eligibility::{self, BufferSnapshot, Decision};
use crate::job::{ActiveJob, StartFailure};
use crate::report;
use crate::state::Session;

const MAX_STALE_RETRIES: u8 = 2;

pub(super) fn format_buffer() -> Result<(), Error> {
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) => snapshot,
        Decision::Ineligible(reason) => return ui_message::message(reason.message()),
    };
    let settings = config::load()?;
    cancel_active()?;
    start_format(snapshot, settings, 0)
}

fn start_format(snapshot: BufferSnapshot, settings: Settings, retries: u8) -> Result<(), Error> {
    let timer = editor_schedule::after(settings.timeout_ms, None)?;
    let mut job = match ActiveJob::start(&settings) {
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
    job.transfer_input(&snapshot.text);
    lock_runtime().attach(snapshot, job, timer, settings, retries);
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
    match apply::apply_formatted(&session.snapshot, &formatted) {
        Outcome::Unchanged | Outcome::Applied => finish(failure),
        Outcome::Conflict if session.retries < MAX_STALE_RETRIES => {
            record_error(&mut failure, rerun(session));
            finish(failure)
        }
        Outcome::Conflict => {
            record_error(&mut failure, ui_message::message(report::BUFFER_CHANGED));
            finish(failure)
        }
        Outcome::Failed => {
            record_error(&mut failure, ui_message::message(report::APPLY_FAILED));
            finish(failure)
        }
    }
}

fn rerun(session: Session) -> Result<(), Error> {
    let buffer = session.snapshot.buffer;
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) if snapshot.buffer == buffer => snapshot,
        _ => return Ok(()),
    };
    start_format(snapshot, session.settings, session.retries + 1)
}
