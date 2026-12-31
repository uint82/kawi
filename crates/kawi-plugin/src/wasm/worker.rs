use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::Value;

use super::backoff::Backoff;
use super::bridge::OperationWakes;
use super::cancellation::Cancellation;
use crate::capability::{
    is_callback_allowed, is_event_allowed, is_job_callback_allowed, is_timer_callback_allowed,
    CapabilityRegistry,
};
use crate::environment::HostEnvironment;
use crate::error::PluginError;
use crate::host::{send_event, set_status, PluginHostEvent, PluginStatus};
use crate::manifest::LoadedPlugin;
use crate::memory::PluginMemory;
use crate::protocol::{InvocationContext, RpcError};

use self::handle::WasmCommand;
pub(crate) use self::handle::WasmWorkerHandle;
use super::session::{Session, SessionInit};
use super::state::{fail_pending, pending_calls, PendingCalls};
use super::wait::InvocationWait;

const COMMAND_QUEUE: usize = 64;
const SESSION_NOT_READY: &str = "wasm session is not ready";

#[cfg(test)]
pub(crate) fn start_wasm_worker(
    plugin: LoadedPlugin,
    capabilities: CapabilityRegistry,
    environment: HostEnvironment,
    events: mpsc::Sender<PluginHostEvent>,
    wake: mpsc::Sender<()>,
) -> WasmWorkerHandle {
    start_wasm_worker_with_pool(
        plugin,
        capabilities,
        environment,
        events,
        wake,
        kawi_process::ProcessPool::new(crate::protocol::MAX_CHILD_PROCESSES_PER_PLUGIN),
        PluginMemory::new(),
    )
}

pub(crate) fn start_wasm_worker_with_pool(
    plugin: LoadedPlugin,
    capabilities: CapabilityRegistry,
    environment: HostEnvironment,
    events: mpsc::Sender<PluginHostEvent>,
    wake: mpsc::Sender<()>,
    pool: kawi_process::ProcessPool,
    memory: PluginMemory,
) -> WasmWorkerHandle {
    let environment = environment.with_plugin_data(plugin.data_dir.clone());
    let (commands, receiver) = mpsc::sync_channel(COMMAND_QUEUE);
    let status = Arc::new(Mutex::new(PluginStatus::Stopped));
    let event_filter = Arc::new(Mutex::new(
        plugin.manifest.subscribes.iter().cloned().collect(),
    ));
    let pending = pending_calls();
    let cancellation = Cancellation::new();
    let operation_wakes = OperationWakes::default();
    let wait = InvocationWait::default();
    let handle = WasmWorkerHandle {
        commands,
        status: Arc::clone(&status),
        event_filter: Arc::clone(&event_filter),
        pending: Arc::clone(&pending),
        cancellation: cancellation.clone(),
        requirements: Arc::new(plugin.command_requirements()),
        operation_wakes: operation_wakes.clone(),
        wait: wait.clone(),
    };
    let name = plugin.manifest.name.clone();
    let worker = WasmWorker {
        plugin,
        capabilities,
        environment,
        events: events.clone(),
        wake: wake.clone(),
        operation_wakes,
        wait,
        status,
        pending,
        cancellation,
        pool,
        memory,
        session: None,
        start_error: None,
        backoff: Backoff::new(),
    };
    let error_status = Arc::clone(&handle.status);
    let error_name = name.clone();
    let spawn = thread::Builder::new()
        .name(format!("kawi-wasm-{name}"))
        .spawn(move || worker.run(receiver));
    if let Err(error) = spawn {
        set_status(
            &error_status,
            &events,
            &wake,
            &error_name,
            PluginStatus::Error(error.to_string()),
        );
    }
    handle
}

struct WasmWorker {
    plugin: LoadedPlugin,
    capabilities: CapabilityRegistry,
    environment: HostEnvironment,
    events: mpsc::Sender<PluginHostEvent>,
    wake: mpsc::Sender<()>,
    operation_wakes: OperationWakes,
    wait: InvocationWait,
    status: Arc<Mutex<PluginStatus>>,
    pending: PendingCalls,
    cancellation: Cancellation,
    pool: kawi_process::ProcessPool,
    memory: PluginMemory,
    session: Option<Session>,
    start_error: Option<PluginError>,
    backoff: Backoff,
}

fn next_command(
    commands: &Receiver<WasmCommand>,
    cancellation: &Cancellation,
) -> Option<WasmCommand> {
    if matches!(cancellation.error(), Some(PluginError::Shutdown)) {
        // A full queue can reject the shutdown command itself, so drain it instead of waiting.
        commands.try_recv().ok()
    } else {
        commands.recv().ok()
    }
}

impl WasmWorker {
    fn run(mut self, commands: Receiver<WasmCommand>) {
        while let Some(command) = next_command(&commands, &self.cancellation) {
            match command {
                WasmCommand::Restart => self.restart(),
                WasmCommand::Shutdown => break,
                WasmCommand::Barrier(done) => {
                    let _ = done.try_send(());
                }
                command if self.cancellation.is_requested() => self.discard_queued_command(command),
                WasmCommand::Activate => self.activate(),
                WasmCommand::Invoke {
                    request,
                    command,
                    args,
                    context,
                } => self.handle_invocation(request, command, args, context),
                WasmCommand::Notify { event, payload } => self.handle_event(&event, payload),
                WasmCommand::Callback {
                    registration,
                    event,
                    payload,
                } => self.handle_callback(registration, &event, payload),
                WasmCommand::TimerCallback { timer, payload } => {
                    self.handle_timer_callback(timer, payload)
                }
                WasmCommand::JobCallback { job } => self.handle_job_callback(job),
            }
        }
        self.shutdown();
    }

    fn discard_queued_command(&self, command: WasmCommand) {
        let WasmCommand::Invoke { request, .. } = command else {
            return;
        };
        if let Some(error) = self.cancellation.error() {
            self.finish_request(request, Err(error));
        }
    }

    fn start(&mut self) {
        if self.session.is_some() {
            return;
        }
        self.set_status(PluginStatus::Starting);
        match self.build_session().and_then(|mut session| {
            session.initialize()?;
            Ok(session)
        }) {
            Ok(session) => {
                self.session = Some(session);
                self.start_error = None;
                self.set_status(PluginStatus::Ready);
            }
            Err(_) if self.cancellation.is_requested() => {}
            Err(error) => {
                self.emit_capability_requirements(&error);
                self.start_error = Some(error.clone());
                self.backoff.record_failure();
                self.update_backoff_status();
                self.log(error.to_string());
            }
        }
    }

    fn build_session(&self) -> Result<Session, PluginError> {
        Session::open(
            &self.plugin,
            &self.capabilities,
            &self.environment,
            SessionInit {
                events: self.events.clone(),
                wake: self.wake.clone(),
                pending: Arc::clone(&self.pending),
                cancellation: self.cancellation.clone(),
                pool: self.pool.clone(),
                operation_wakes: self.operation_wakes.clone(),
                memory: self.memory.clone(),
                wait: self.wait.clone(),
            },
        )
    }

    fn activate(&mut self) {
        if let Err(error) = self.backoff.check() {
            self.log(error.to_string());
            self.update_backoff_status();
            return;
        }
        self.ensure_start();
    }

    fn ensure_start(&mut self) {
        if self.session.is_none() {
            self.start();
        }
    }

    fn handle_invocation(
        &mut self,
        request: u64,
        command: String,
        args: Value,
        _context: InvocationContext,
    ) {
        if let Some(capability) = self.plugin.denied_command(&self.capabilities, &command) {
            self.finish_request(
                request,
                Err(PluginError::Rpc(RpcError::capability_denied(
                    capability.name(),
                    None,
                ))),
            );
            return;
        }
        self.wait.begin(request);
        let result = match self.backoff.check() {
            Ok(()) => self.service_call(|session| session.invoke(&command, args)),
            Err(error) => {
                self.update_backoff_status();
                Err(error)
            }
        };
        self.finish_request(request, result);
    }

    fn finish_request(&self, request: u64, result: Result<Value, PluginError>) {
        self.wait.finish(request);
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::InvocationFinished {
                plugin: self.plugin.manifest.name.clone(),
                request,
                result,
            },
        );
    }

    /// Runs one guest entry point and keeps the session only while the guest is
    /// healthy. RPC errors are valid replies, so they do not count as crashes.
    fn service_call<T>(
        &mut self,
        call: impl FnOnce(&mut Session) -> Result<T, PluginError>,
    ) -> Result<T, PluginError> {
        self.ensure_start();
        let Some(mut session) = self.session.take() else {
            return Err(self
                .cancellation
                .error()
                .unwrap_or_else(|| self.session_unavailable()));
        };
        let result = call(&mut session);
        if self.cancellation.is_requested() {
            drop(session);
        } else if matches!(&result, Err(error) if error.is_transport_failure()) {
            self.backoff.record_failure();
            self.update_backoff_status();
        } else {
            self.session = Some(session);
            self.backoff.record_success();
            self.set_status(PluginStatus::Ready);
        }
        if let Err(error) = &result {
            self.log(error.to_string());
        }
        result
    }

    fn session_unavailable(&self) -> PluginError {
        self.start_error
            .clone()
            .unwrap_or_else(|| PluginError::Initialize(SESSION_NOT_READY.to_string()))
    }

    fn handle_event(&mut self, event: &str, payload: Value) {
        if !is_event_allowed(&self.capabilities, &self.plugin.manifest.name, event) {
            return;
        }
        if let Err(error) = self.backoff.check() {
            self.log(error.to_string());
            return;
        }
        let _ = self.service_call(|session| session.event(event, payload));
    }

    fn handle_timer_callback(&mut self, timer: u64, payload: Option<String>) {
        if !is_timer_callback_allowed(&self.capabilities, &self.plugin.manifest.name) {
            return;
        }
        if let Err(error) = self.backoff.check() {
            self.log(error.to_string());
            return;
        }
        let _ = self.service_call(|session| session.timer_callback(timer, payload));
    }

    fn handle_callback(&mut self, registration: u64, event: &str, payload: Value) {
        if !is_callback_allowed(&self.capabilities, &self.plugin.manifest.name, event) {
            return;
        }
        if let Err(error) = self.backoff.check() {
            self.log(error.to_string());
            return;
        }
        let _ = self.service_call(|session| session.callback(registration, event, payload));
    }

    fn handle_job_callback(&mut self, job: u64) {
        if !is_job_callback_allowed(&self.capabilities, &self.plugin.manifest.name) {
            return;
        }
        if let Err(error) = self.backoff.check() {
            self.log(error.to_string());
            return;
        }
        let _ = self.service_call(|session| session.job_callback(job));
    }

    fn restart(&mut self) {
        self.cancellation.clear_restart();
        if self.cancellation.is_requested() {
            return;
        }
        self.session = None;
        self.start_error = None;
        self.backoff.reset();
        self.set_status(PluginStatus::Stopped);
        self.start();
    }

    fn shutdown(&mut self) {
        self.session = None;
        self.start_error = None;
        self.set_status(PluginStatus::Stopped);
        fail_pending(
            &self.pending,
            RpcError::new(crate::protocol::PLUGIN_UNAVAILABLE, "plugin stopped"),
        );
    }

    fn update_backoff_status(&self) {
        if self.backoff.is_disabled() {
            self.set_status(PluginStatus::Disabled);
        } else {
            let remaining_ms = self.backoff.remaining().as_millis() as u64;
            self.set_status(PluginStatus::Backoff { remaining_ms });
        }
    }

    fn set_status(&self, status: PluginStatus) {
        set_status(
            &self.status,
            &self.events,
            &self.wake,
            &self.plugin.manifest.name,
            status,
        );
    }

    fn log(&self, line: String) {
        send_event(
            &self.events,
            &self.wake,
            PluginHostEvent::Log {
                plugin: self.plugin.manifest.name.clone(),
                line,
            },
        );
    }
}

mod consent;
mod handle;
#[cfg(test)]
mod tests;
