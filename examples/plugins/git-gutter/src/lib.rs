mod baseline;
mod diff;
mod driver;
mod errors;
mod git;
mod limits;
mod path;
mod refresh;
mod signs;
mod state;

use std::sync::{Mutex, MutexGuard};

use driver::ActiveRun;
use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    AutocmdCallback, Callback, CallbackEvent, Guest as CallbackGuest, ProcessJob,
};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event, TimerFired};
use kawi_plugin_sdk::{editor_autocmds, editor_schedule};

use baseline::BaselineCache;
use limits::INITIAL_DELAY_MS;
use state::TrackedState;

const HOST_PROTOCOL: u32 = 1;
const REFRESH_PAYLOAD: &str = "refresh";
const AUTOCOMMANDS: [&str; 4] = [
    "buffer_changed",
    "file_saved",
    "buffer_enter",
    "buffer_closed",
];

#[derive(Default)]
struct Runtime {
    state: TrackedState,
    cache: BaselineCache,
    run: Option<ActiveRun>,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

struct GitGutter;

impl Guest for GitGutter {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != HOST_PROTOCOL {
            return Err(errors::invalid(format!(
                "unsupported host protocol: {host_protocol}"
            )));
        }
        for event in AUTOCOMMANDS {
            editor_autocmds::register(&editor_autocmds::AutocmdSpec {
                event: event.to_string(),
                pattern: None,
                buffer: None,
                once: false,
            })?;
        }
        let timer = editor_schedule::after(INITIAL_DELAY_MS, Some(REFRESH_PAYLOAD))?;
        let mut runtime = Runtime::default();
        runtime.state.set_pending_timer(timer);
        *lock_runtime() = Some(runtime);
        Ok(())
    }

    async fn invoke_command(_id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for GitGutter {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        match callback {
            Callback::Autocmd(autocmd) => handle_autocmd(autocmd),
            Callback::Timer(fired) => handle_timer(fired),
            Callback::ProcessJob(ProcessJob { job }) => handle_job(job),
        }
    }
}

fn handle_autocmd(callback: AutocmdCallback) -> Result<(), Error> {
    let mut guard = lock_runtime();
    let Some(runtime) = guard.as_mut() else {
        return Ok(());
    };
    match callback.event {
        CallbackEvent::Legacy(Event::BufferEnter(event)) => {
            let delay = runtime.state.on_buffer_enter(event.buffer);
            schedule(&mut runtime.state, delay)?;
            driver::cancel(&mut runtime.run);
            Ok(())
        }
        CallbackEvent::Legacy(Event::BufferChanged(event)) => {
            match runtime.state.on_buffer_changed(event.buffer) {
                Some(delay) => {
                    schedule(&mut runtime.state, delay)?;
                    driver::cancel(&mut runtime.run);
                    Ok(())
                }
                None => Ok(()),
            }
        }
        CallbackEvent::Legacy(Event::FileSaved(event)) => {
            match runtime.state.on_file_saved(event.buffer) {
                Some(delay) => {
                    schedule(&mut runtime.state, delay)?;
                    driver::cancel(&mut runtime.run);
                    Ok(())
                }
                None => Ok(()),
            }
        }
        CallbackEvent::Legacy(Event::BufferClosed(event)) => {
            if runtime.state.on_buffer_closed(event.buffer) {
                if let Some(timer) = runtime.state.take_pending_timer() {
                    editor_schedule::cancel(timer)?;
                }
                driver::cancel_buffer(&mut runtime.run, event.buffer);
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn handle_timer(fired: TimerFired) -> Result<(), Error> {
    let mut guard = lock_runtime();
    let Some(runtime) = guard.as_mut() else {
        return Ok(());
    };
    if runtime.state.timer_fired(fired.timer) {
        driver::refresh(&mut runtime.state, &mut runtime.run);
    }
    Ok(())
}

fn handle_job(job: u64) -> Result<(), Error> {
    let mut guard = lock_runtime();
    let Some(runtime) = guard.as_mut() else {
        return Ok(());
    };
    driver::handle_job(&mut runtime.cache, &mut runtime.run, job);
    Ok(())
}

fn schedule(state: &mut TrackedState, delay_ms: u32) -> Result<(), Error> {
    if let Some(previous) = state.take_pending_timer() {
        editor_schedule::cancel(previous)?;
    }
    let timer = editor_schedule::after(delay_ms, Some(REFRESH_PAYLOAD))?;
    state.set_pending_timer(timer);
    Ok(())
}

fn lock_runtime() -> MutexGuard<'static, Option<Runtime>> {
    RUNTIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

kawi_plugin_sdk::export!(GitGutter);
