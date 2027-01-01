pub mod config;
mod eligibility;
mod job;
mod report;
mod state;

use std::sync::{Mutex, MutexGuard};

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, CallbackEvent, Guest as CallbackGuest, ProcessJob,
};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event, TimerFired};
use kawi_plugin_sdk::{
    editor_autocmds, editor_commands, editor_schedule, ui_message, INTERNAL_ERROR, INVALID_PARAMS,
};

use eligibility::Decision;
use job::{ActiveJob, Poll, StartFailure};
use state::{RuntimeState, Session};

const HOST_PROTOCOL: u32 = 1;
const COMMAND_ID: &str = "format-buffer";
const COMMAND_NAME: &str = "formatter.format-buffer";
const COMMAND_TITLE: &str = "Format Buffer";
const COMMAND_DESCRIPTION: &str = "Format the active buffer with rustfmt";
const UNKNOWN_COMMAND_MESSAGE: &str = "Formatter: unknown command";
const UNEXPECTED_ARGUMENT_MESSAGE: &str = "Formatter: unexpected argument";
const UNEXPECTED_REGISTRATION_MESSAGE: &str = "Formatter: unexpected command registration";
const AUTOCOMMANDS: [&str; 4] = [
    "buffer_changed",
    "file_saved",
    "buffer_enter",
    "buffer_closed",
];

static RUNTIME: Mutex<RuntimeState> = Mutex::new(RuntimeState::new());

struct Formatter;

impl Guest for Formatter {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != HOST_PROTOCOL {
            return Err(error(
                INVALID_PARAMS,
                format!("Formatter: unsupported host protocol: {host_protocol}"),
            ));
        }
        register_command()?;
        register_autocmds()
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        if id != COMMAND_ID {
            return Err(error(INVALID_PARAMS, UNKNOWN_COMMAND_MESSAGE));
        }
        if !args.is_empty() {
            return Err(error(INVALID_PARAMS, UNEXPECTED_ARGUMENT_MESSAGE));
        }
        format_buffer()?;
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for Formatter {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        match callback {
            Callback::Autocmd(autocmd) => handle_autocmd(autocmd.event),
            Callback::Timer(fired) => handle_timer(fired),
            Callback::ProcessJob(ProcessJob { job }) => handle_job(job),
        }
    }
}

fn register_command() -> Result<(), Error> {
    let registered = editor_commands::register(&editor_commands::CommandSpec {
        id: COMMAND_ID.to_string(),
        title: COMMAND_TITLE.to_string(),
        description: Some(COMMAND_DESCRIPTION.to_string()),
        aliases: Vec::new(),
    })?;
    if registered.id != COMMAND_ID || registered.name != COMMAND_NAME {
        return Err(error(INTERNAL_ERROR, UNEXPECTED_REGISTRATION_MESSAGE));
    }
    Ok(())
}

fn register_autocmds() -> Result<(), Error> {
    for event in AUTOCOMMANDS {
        editor_autocmds::register(&editor_autocmds::AutocmdSpec {
            event: event.to_string(),
            pattern: None,
            buffer: None,
            once: false,
        })?;
    }
    Ok(())
}

fn format_buffer() -> Result<(), Error> {
    let snapshot = match eligibility::evaluate_active_buffer()? {
        Decision::Eligible(snapshot) => snapshot,
        Decision::Ineligible(reason) => return ui_message::message(reason.message()),
    };
    let settings = config::load()?;
    cancel_active()?;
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
    job.transfer_input(snapshot.text);
    lock_runtime().attach(snapshot.buffer, job, timer, settings.timeout_ms);
    Ok(())
}

fn handle_autocmd(event: CallbackEvent) -> Result<(), Error> {
    match event {
        CallbackEvent::Legacy(Event::BufferChanged(event)) => cancel_buffer(event.buffer),
        CallbackEvent::Legacy(Event::BufferClosed(event)) => cancel_buffer(event.buffer),
        CallbackEvent::Legacy(Event::BufferEnter(event)) => cancel_switch(event.buffer),
        _ => Ok(()),
    }
}

fn handle_timer(fired: TimerFired) -> Result<(), Error> {
    let Some(session) = lock_runtime().take_for_timer(fired.timer) else {
        return Ok(());
    };
    let message = report::timeout(session.timeout_ms);
    let mut failure = None;
    record_error(&mut failure, session.job.stop());
    record_error(&mut failure, ui_message::message(&message));
    finish(failure)
}

fn handle_job(job: u64) -> Result<(), Error> {
    let Some(session) = lock_runtime().take_for_job(job) else {
        return Ok(());
    };
    let mut session = session;
    match session.job.drain() {
        Poll::Pending => restore(session),
        Poll::Success(_) => finish_completed(session, None),
        Poll::InputFailed => finish_completed(session, Some(report::INPUT_FAILED)),
        Poll::Exit {
            state,
            exit_code,
            signal,
            stderr,
        } => {
            let message = report::exit_failure(state, exit_code, signal, &stderr);
            finish_completed(session, Some(&message))
        }
        Poll::OutputLimit => abort_session(session, Some(report::OUTPUT_LIMIT)),
        Poll::Denied => abort_session(session, Some(report::START_DENIED)),
        Poll::Failed => abort_session(session, Some(report::PROCESS_FAILED)),
    }
}

fn cancel_buffer(buffer: u64) -> Result<(), Error> {
    match lock_runtime().cancel_buffer(buffer) {
        Some(session) => cleanup_session(session),
        None => Ok(()),
    }
}

fn cancel_switch(buffer: u64) -> Result<(), Error> {
    match lock_runtime().cancel_switch(buffer) {
        Some(session) => cleanup_session(session),
        None => Ok(()),
    }
}

fn cancel_active() -> Result<(), Error> {
    match lock_runtime().take() {
        Some(session) => cleanup_session(session),
        None => Ok(()),
    }
}

fn restore(session: Session) -> Result<(), Error> {
    match lock_runtime().restore(session) {
        Ok(()) => Ok(()),
        // A newer callback may have taken over while this job was draining.
        Err(stale) => cleanup_session(stale),
    }
}

fn finish_completed(session: Session, message: Option<&str>) -> Result<(), Error> {
    let mut failure = None;
    record_error(&mut failure, cancel_timer(session.timer));
    if let Some(message) = message {
        record_error(&mut failure, ui_message::message(message));
    }
    finish(failure)
}

fn abort_session(session: Session, message: Option<&str>) -> Result<(), Error> {
    let mut failure = None;
    record_error(&mut failure, cancel_timer(session.timer));
    record_error(&mut failure, session.job.stop());
    if let Some(message) = message {
        record_error(&mut failure, ui_message::message(message));
    }
    finish(failure)
}

fn cleanup_session(session: Session) -> Result<(), Error> {
    abort_session(session, None)
}

fn cancel_timer(timer: u64) -> Result<(), Error> {
    editor_schedule::cancel(timer).map(|_| ())
}

fn record_error(failure: &mut Option<Error>, result: Result<(), Error>) {
    if let Err(error) = result {
        failure.get_or_insert(error);
    }
}

fn finish(failure: Option<Error>) -> Result<(), Error> {
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn lock_runtime() -> MutexGuard<'static, RuntimeState> {
    RUNTIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn error(code: i32, message: impl Into<String>) -> Error {
    Error {
        code,
        message: message.into(),
        capability: None,
    }
}

#[cfg(test)]
mod tests;

kawi_plugin_sdk::export!(Formatter);
