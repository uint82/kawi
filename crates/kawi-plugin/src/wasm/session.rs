use std::collections::BTreeSet;
use std::time::Duration;

use kawi_process::ProcessPool;
use serde_json::Value;
use wasmtime::component::Linker;
use wasmtime::{Store, UpdateDeadline};

use crate::capability::{Capability, CapabilityRegistry};
use crate::component_reader::{read_component, ComponentReadError, MAX_COMPONENT_BYTES};
use crate::environment::HostEnvironment;
use crate::error::PluginError;
use crate::host::{send_event, PluginHostEvent};
use crate::manifest::LoadedPlugin;
use crate::memory::PluginMemory;
use crate::protocol::PROTOCOL_VERSION;

use super::async_streams::block_on;
use super::bindings::kawi::plugin::types::Argument;
use super::bindings::Host_;
use super::bindings::{AutocmdCallback, Callback, Callbacks, ProcessJob, TimerFired};
use super::bridge::{CallDeadline, HostBridgeConfig, OperationWakes};
use super::cancellation::Cancellation;
use super::convert::{
    argument_from_json, argument_to_json, callback_event_from_json, event_from_json,
    rpc_from_wit_error,
};
use super::name_lookup;
use super::net::NetworkPolicy;
use super::output::output_sinks;
use super::policy::missing_import_capabilities;
use super::process::ProcessRunner;
use super::state::{HostBridge, PendingCalls, WasmState};
use super::wait::InvocationWait;
use super::wasi_setup::{build_wasi, WasiSetup};
use super::WasmRuntime;

const WALL_CLOCK_CHECK_TICKS: u64 = 1;

mod linker;
#[cfg(test)]
mod tests;

pub(crate) use linker::add_kawi_interfaces;

pub(crate) struct Session {
    pub(crate) store: Store<WasmState>,
    pub(crate) instance: Host_,
    raw_instance: wasmtime::component::Instance,
    deadline: CallDeadline,
    wait: InvocationWait,
}

pub(crate) struct SessionInit {
    pub(crate) events: std::sync::mpsc::Sender<PluginHostEvent>,
    pub(crate) wake: std::sync::mpsc::Sender<()>,
    pub(crate) pending: PendingCalls,
    pub(crate) cancellation: Cancellation,
    pub(crate) pool: ProcessPool,
    pub(crate) operation_wakes: OperationWakes,
    pub(crate) memory: PluginMemory,
    pub(crate) wait: InvocationWait,
}

impl Session {
    pub(crate) fn initialize(&mut self) -> Result<(), PluginError> {
        self.begin_call();
        let instance = &self.instance;
        let deadline = self.deadline.clone();
        let result = flatten(block_on(
            self.store.run_concurrent(async move |accessor| {
                instance
                    .kawi_plugin_lifecycle()
                    .call_init(
                        accessor,
                        u32::try_from(PROTOCOL_VERSION).unwrap_or(u32::MAX),
                    )
                    .await
            }),
            &deadline,
            &self.wait,
        ));
        match self.finish_call(result) {
            Err(error @ (PluginError::Timeout | PluginError::Restart | PluginError::Shutdown)) => {
                Err(error)
            }
            Err(error) => Err(PluginError::Initialize(format!("wasm init: {error:#}"))),
            Ok(Err(error)) => Err(PluginError::Initialize(error.message)),
            Ok(Ok(())) => Ok(()),
        }
    }

    pub(crate) fn invoke(&mut self, command: &str, args: Value) -> Result<Value, PluginError> {
        let args = wasm_arguments(args)?;
        let command = command.to_string();
        self.begin_call();
        let instance = &self.instance;
        let deadline = self.deadline.clone();
        let result = flatten(block_on(
            self.store.run_concurrent(async move |accessor| {
                instance
                    .kawi_plugin_lifecycle()
                    .call_invoke_command(accessor, command, args)
                    .await
            }),
            &deadline,
            &self.wait,
        ));
        let result = self.finish_call(result)?;
        match result {
            Ok(value) => argument_to_json(value),
            Err(error) => Err(rpc_from_wit_error(error)),
        }
    }

    pub(crate) fn event(&mut self, event: &str, payload: Value) -> Result<(), PluginError> {
        let event = event_from_json(event, payload).map_err(PluginError::Rpc)?;
        self.begin_call();
        let instance = &self.instance;
        let deadline = self.deadline.clone();
        let result = flatten(block_on(
            self.store.run_concurrent(async move |accessor| {
                instance
                    .kawi_plugin_lifecycle()
                    .call_on_event(accessor, event)
                    .await
            }),
            &deadline,
            &self.wait,
        ));
        self.finish_call(result)
    }

    pub(crate) fn callback(
        &mut self,
        registration: u64,
        event: &str,
        payload: Value,
    ) -> Result<(), PluginError> {
        let callback = Callback::Autocmd(AutocmdCallback {
            registration,
            event: callback_event_from_json(event, payload).map_err(PluginError::Rpc)?,
        });
        self.call_callback(callback)
    }

    pub(crate) fn timer_callback(
        &mut self,
        timer: u64,
        payload: Option<String>,
    ) -> Result<(), PluginError> {
        self.call_callback(Callback::Timer(TimerFired { timer, payload }))
    }

    pub(crate) fn job_callback(&mut self, job: u64) -> Result<(), PluginError> {
        self.call_callback(Callback::ProcessJob(ProcessJob { job }))
    }

    fn call_callback(&mut self, callback: Callback) -> Result<(), PluginError> {
        let callbacks = Callbacks::new(&mut self.store, &self.raw_instance)
            .map_err(|error| PluginError::Trap(format!("wasm callback: {error:#}")))?;
        self.begin_call();
        let deadline = self.deadline.clone();
        let result = flatten(block_on(
            self.store.run_concurrent(async move |accessor| {
                callbacks
                    .kawi_plugin_callback_handler()
                    .call_on_callback(accessor, callback)
                    .await
            }),
            &deadline,
            &self.wait,
        ));
        self.finish_call(result)?.map_err(rpc_from_wit_error)
    }

    fn begin_call(&mut self) {
        self.store.set_epoch_deadline(WALL_CLOCK_CHECK_TICKS);
        self.store.data().begin_call();
    }

    fn finish_call<T>(&mut self, result: wasmtime::Result<T>) -> Result<T, PluginError> {
        let failure = self.store.data().call_failure();
        self.store.data_mut().clear_call();
        self.store.data_mut().drain_output();
        finish_wasm_result(failure, result)
    }
}

fn flatten<T>(result: wasmtime::Result<wasmtime::Result<T>>) -> wasmtime::Result<T> {
    result.and_then(|inner| inner)
}

fn finish_wasm_result<T>(
    failure: Option<PluginError>,
    result: wasmtime::Result<T>,
) -> Result<T, PluginError> {
    if let Some(error) = failure {
        return Err(error);
    }
    result.map_err(|error| PluginError::Trap(format!("wasm trap: {error:#}")))
}

fn wasm_arguments(value: Value) -> Result<Vec<Argument>, PluginError> {
    let values = match value {
        Value::Null => Vec::new(),
        Value::Array(values) => values,
        value => vec![value],
    };
    values
        .into_iter()
        .map(|value| argument_from_json(value).map_err(PluginError::Rpc))
        .collect()
}

fn ensure_plugin_data(
    plugin: &LoadedPlugin,
    environment: &HostEnvironment,
) -> Result<(), PluginError> {
    let needs_data = plugin
        .manifest
        .capability_requests
        .iter()
        .any(|(_, scope)| {
            matches!(
                scope,
                crate::capability::Scope::Paths(paths)
                    if paths.iter().any(|path| crate::environment::uses_plugin_data(path))
            )
        });
    if !needs_data {
        return Ok(());
    }
    environment
        .ensure_plugin_data()
        .map(|_| ())
        .map_err(|error| PluginError::Initialize(format!("cannot create plugin data: {error}")))
}

impl Session {
    pub(crate) fn open(
        plugin: &LoadedPlugin,
        capabilities: &CapabilityRegistry,
        environment: &HostEnvironment,
        init: SessionInit,
    ) -> Result<Self, PluginError> {
        let SessionInit {
            events,
            wake,
            pending,
            cancellation,
            pool,
            operation_wakes,
            memory,
            wait,
        } = init;
        ensure_plugin_data(plugin, environment)?;
        let path = plugin
            .component_path()
            .ok_or_else(|| PluginError::Initialize("missing component path".to_string()))?;
        let bytes = read_component(&path, MAX_COMPONENT_BYTES).map_err(|error| match error {
            error @ ComponentReadError::TooLarge => PluginError::Initialize(error.to_string()),
            error @ ComponentReadError::Io(_) => {
                PluginError::Initialize(format!("cannot read component: {error}"))
            }
        })?;
        let runtime = WasmRuntime::new()?;
        let requested = plugin
            .manifest
            .capability_requests
            .iter()
            .map(|(capability, _)| capability)
            .collect::<BTreeSet<_>>();
        let requested_imports = requested.iter().copied().collect::<Vec<_>>();
        let (component, inspection) =
            runtime.inspect_component(&bytes, plugin.component_hash(), &requested_imports)?;
        if let Some(warning) = &inspection.cache_warning {
            send_event(
                &events,
                &wake,
                PluginHostEvent::Log {
                    plugin: plugin.manifest.name.clone(),
                    line: warning.clone(),
                },
            );
        }
        let granted = Capability::ALL
            .into_iter()
            .filter(|capability| capabilities.has(&plugin.manifest.name, *capability))
            .collect::<BTreeSet<_>>();
        let missing = missing_import_capabilities(
            inspection.imports.iter().map(String::as_str),
            &requested,
            &granted,
        );
        if !missing.is_empty() {
            return Err(PluginError::MissingCapabilities(missing));
        }
        let mut linker = Linker::new(runtime.engine());
        add_kawi_interfaces(&mut linker, capabilities, &plugin.manifest.name)?;
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
            .map_err(|error| PluginError::Initialize(format!("wasi linker: {error}")))?;
        super::connection_cap::add_to_linker(&mut linker)
            .map_err(|error| PluginError::Initialize(format!("wasi connection cap: {error}")))?;
        name_lookup::add_to_linker(&mut linker)
            .map_err(|error| PluginError::Initialize(format!("wasi name lookup: {error}")))?;
        let (stdout, stderr) = output_sinks();
        let network = NetworkPolicy::from_scope(
            capabilities
                .scope(&plugin.manifest.name, Capability::NetConnect)
                .as_ref(),
        );
        for warning in network.warnings() {
            send_event(
                &events,
                &wake,
                PluginHostEvent::Log {
                    plugin: plugin.manifest.name.clone(),
                    line: warning.clone(),
                },
            );
        }
        let mut warnings = Vec::new();
        let wasi = build_wasi(
            WasiSetup {
                plugin,
                capabilities,
                environment,
                network: network.clone(),
                stdout: stdout.clone(),
                stderr: stderr.clone(),
            },
            &mut warnings,
        )?;
        for warning in warnings {
            send_event(
                &events,
                &wake,
                PluginHostEvent::Log {
                    plugin: plugin.manifest.name.clone(),
                    line: warning,
                },
            );
        }
        let timeout = Duration::from_millis(plugin.manifest.timeout_ms);
        let process = ProcessRunner::with_pool(
            plugin.clone(),
            capabilities.clone(),
            environment.clone(),
            pool,
            cancellation.clone(),
        );
        let bridge = HostBridge::new(HostBridgeConfig {
            plugin: plugin.manifest.name.clone(),
            events,
            wake,
            pending,
            cancellation,
            timeout,
            operation_wakes,
            wait: wait.clone(),
        });
        let state = WasmState::new(wasi, network, bridge, process, stdout, stderr, memory);
        let mut store = Store::new(runtime.engine(), state);
        store.limiter(|state| &mut state.limits);
        store.epoch_deadline_callback(|context| {
            if let Some(error) = context.data().call_failure() {
                Err(wasmtime::Error::msg(error.to_string()))
            } else {
                Ok(UpdateDeadline::Continue(WALL_CLOCK_CHECK_TICKS))
            }
        });
        store.data_mut().begin_call();
        store.set_epoch_deadline(WALL_CLOCK_CHECK_TICKS);
        let pre = linker
            .instantiate_pre(&component)
            .map_err(|error| PluginError::Initialize(format!("wasm instantiate: {error}")))?;
        let deadline = store.data().bridge.deadline();
        let result = block_on(pre.instantiate_async(&mut store), &deadline, &wait).and_then(
            |raw_instance| {
                Host_::new(&mut store, &raw_instance).map(|instance| (raw_instance, instance))
            },
        );
        let failure = store.data().call_failure();
        store.data_mut().clear_call();
        if let Some(error) = failure {
            return Err(error);
        }
        let (raw_instance, instance) = result
            .map_err(|error| PluginError::Initialize(format!("wasm instantiate: {error}")))?;
        Ok(Self {
            store,
            instance,
            raw_instance,
            deadline,
            wait,
        })
    }
}
