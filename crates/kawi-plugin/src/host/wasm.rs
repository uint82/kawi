use std::sync::mpsc::Sender;

use super::disabled::DisabledWorker;
use super::host_worker::HostWorker;
use crate::capability::CapabilityRegistry;
use crate::environment::HostEnvironment;
use crate::host::{send_event, PluginHostEvent};
use crate::manifest::LoadedPlugin;
use crate::memory::PluginMemory;
use kawi_process::ProcessPool;

#[cfg(feature = "wasm")]
pub(super) fn wasm_worker(
    plugin: LoadedPlugin,
    capabilities: &CapabilityRegistry,
    environment: &HostEnvironment,
    events: &Sender<PluginHostEvent>,
    wake: &Sender<()>,
    pool: &ProcessPool,
    memory: PluginMemory,
) -> HostWorker {
    if let Some(reason) = plugin.disabled_reason.clone() {
        send_event(
            events,
            wake,
            PluginHostEvent::Log {
                plugin: plugin.manifest.name.clone(),
                line: reason.clone(),
            },
        );
        return HostWorker::Disabled(DisabledWorker::new(
            plugin,
            reason,
            events.clone(),
            wake.clone(),
        ));
    }
    HostWorker::Wasm(crate::wasm::worker::start_wasm_worker_with_pool(
        plugin,
        capabilities.clone(),
        environment.clone(),
        events.clone(),
        wake.clone(),
        pool.clone(),
        memory,
    ))
}

#[cfg(not(feature = "wasm"))]
pub(super) fn wasm_worker(
    plugin: LoadedPlugin,
    _capabilities: &CapabilityRegistry,
    _environment: &HostEnvironment,
    events: &Sender<PluginHostEvent>,
    wake: &Sender<()>,
    _pool: &ProcessPool,
    _memory: PluginMemory,
) -> HostWorker {
    let message = plugin
        .disabled_reason
        .clone()
        .unwrap_or_else(|| "wasm support is not enabled in this build".to_string());
    send_event(
        events,
        wake,
        PluginHostEvent::Log {
            plugin: plugin.manifest.name.clone(),
            line: message.clone(),
        },
    );
    HostWorker::Disabled(DisabledWorker::new(
        plugin,
        message,
        events.clone(),
        wake.clone(),
    ))
}
