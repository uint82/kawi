use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::keymap::{Binding, KeymapResolver};
use kawi_editor::BufferInfo;
use kawi_plugin::{
    Capability, CapabilityRegistry, HostEnvironment, InvocationContext, LoadedPlugin,
    PluginCatalog, PluginError, PluginHost, PluginHostEvent, PluginLock, PluginStatus, RpcError,
    Scope,
};
use serde_json::Value;

use super::coalesce::PendingBufferEvent;
use super::queue::{QueueCounters, QueuedInvocation};
use super::settings::PluginSettings;
use super::tickets::{DropReason, TicketFailure, TicketId, TrackedInvocation};

mod capability;
mod settings;
mod support;

const MAX_LOG_LINES: usize = 200;
pub(crate) const MESSAGE_THROTTLE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(crate) struct DenialRecord {
    pub(super) count: u64,
}

#[derive(Debug)]
pub(super) struct DiagnosticWindow {
    pub(super) started: Instant,
    pub(super) count: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct DeliveredDiagnostics {
    pub(super) path: String,
    pub(super) summaries: Vec<kawi_plugin::DiagnosticSummary>,
}

#[derive(Default)]
pub(crate) struct PluginRuntime {
    pub(super) host: Option<PluginHost>,
    pub(super) events: Option<Receiver<PluginHostEvent>>,
    pub(super) catalog: PluginCatalog,
    pub(super) targets: Vec<Option<PluginCommandTarget>>,
    pub(super) free_targets: Vec<u32>,
    pub(super) runtime_commands:
        BTreeMap<String, BTreeMap<String, super::extensions::RuntimeCommand>>,
    pub(super) runtime_keymaps: BTreeMap<String, Vec<super::keymaps::RuntimeKeymap>>,
    pub(super) autocmds: Vec<super::autocmds::AutocmdRegistration>,
    pub(super) next_autocmd_id: u64,
    pub(super) timers: BTreeMap<u64, super::timers::PluginTimer>,
    pub(super) next_timer_id: u64,
    pub(super) global_variables: BTreeMap<String, Value>,
    pub(super) plugin_variables: BTreeMap<String, BTreeMap<String, Value>>,
    pub(super) buffer_variables: BTreeMap<u64, BTreeMap<String, Value>>,
    pub(super) window_variables: BTreeMap<u64, BTreeMap<String, Value>>,
    pub(super) owned_buffers: BTreeMap<u64, String>,
    pub(super) bindings: Vec<Binding>,
    pub(super) queues: BTreeMap<String, VecDeque<QueuedInvocation>>,
    pub(super) queue_stats: BTreeMap<String, QueueCounters>,
    pub(super) in_flight: BTreeSet<String>,
    pub(super) tracked: BTreeMap<u64, TrackedInvocation>,
    pub(super) stopped_finishes: BTreeSet<u64>,
    pub(super) ticket_failures: Vec<TicketFailure>,
    pub(super) busy_messages: BTreeMap<String, Instant>,
    pub(super) queue_wait_override: Option<Duration>,
    pub(super) logs: BTreeMap<String, VecDeque<String>>,
    pub(super) known_buffers: BTreeMap<u64, BufferInfo>,
    pub(super) known_windows: BTreeMap<u64, u64>,
    pub(super) pending: BTreeMap<(String, u64), PendingBufferEvent>,
    pub(super) last_delivered: BTreeMap<(String, u64), u64>,
    pub(super) last_mode: Option<(u64, String)>,
    pub(super) last_active_buffer: Option<u64>,
    pub(super) last_active_window: Option<(u64, u64)>,
    pub(super) last_cursor: Option<(u64, kawi_plugin::Position)>,
    pub(super) last_selection: Option<(u64, Option<kawi_plugin::Selection>)>,
    pub(super) last_focus: Option<Option<(u64, u64)>>,
    #[cfg(test)]
    pub(super) test_events: Vec<(String, Value)>,
    pub(super) last_diagnostics_revision: u64,
    pub(super) delivered_diagnostics: BTreeMap<u64, DeliveredDiagnostics>,
    pub(super) resync_buffers: BTreeSet<(String, u64)>,
    pub(super) pending_activation_events: BTreeMap<String, VecDeque<(String, Value)>>,
    pub(super) installed_dir: Option<PathBuf>,
    pub(super) dev_dir: Option<PathBuf>,
    pub(super) managed_data: Option<PathBuf>,
    pub(super) dev_data: Option<PathBuf>,
    pub(super) lock: PluginLock,
    pub(super) dev_plugins: BTreeSet<String>,
    pub(super) workspace: Option<PathBuf>,
    pub(super) environment: Option<HostEnvironment>,
    pub(super) wake: Option<std::sync::mpsc::Sender<()>>,
    pub(super) capabilities: CapabilityRegistry,
    pub(super) tasks: super::tasks::PluginTaskManager,
    pub(super) denials: BTreeMap<(String, Capability), DenialRecord>,
    pub(super) warnings: BTreeMap<String, Vec<String>>,
    pub(super) last_message: BTreeMap<String, Instant>,
    pub(super) throttled_messages: BTreeMap<String, u64>,
    pub(super) diagnostic_windows: BTreeMap<String, DiagnosticWindow>,
    pub(super) settings: PluginSettings,
}

pub(crate) struct PluginCommandTarget {
    pub(super) plugin: String,
    pub(super) command: String,
    pub(super) required: Vec<Capability>,
    pub(super) coalesce: bool,
    pub(super) accepts_args: bool,
}

impl PluginRuntime {
    pub(crate) fn target(&self, index: u32) -> Option<(&str, &str)> {
        self.targets
            .get(index as usize)
            .and_then(Option::as_ref)
            .map(|target| (target.plugin.as_str(), target.command.as_str()))
    }

    pub(super) fn take_target_slot(&mut self, target: PluginCommandTarget) -> u32 {
        match self.free_targets.pop() {
            Some(index) => {
                self.targets[index as usize] = Some(target);
                index
            }
            None => {
                let index = self.targets.len() as u32;
                self.targets.push(Some(target));
                index
            }
        }
    }

    pub(super) fn release_target_slot(&mut self, index: u32) {
        if let Some(slot) = self.targets.get_mut(index as usize) {
            *slot = None;
            self.free_targets.push(index);
        }
    }

    pub(crate) fn invoke_named(
        &self,
        plugin: &str,
        command: &str,
        args: Value,
        context: InvocationContext,
    ) -> Result<u64, PluginError> {
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| PluginError::Spawn("plugin host is not running".to_string()))?;
        host.invoke(plugin, command, args, context)
    }

    pub(super) fn track_invocation(
        &mut self,
        request: u64,
        plugin: &str,
        command: &str,
        tickets: Vec<TicketId>,
    ) {
        self.tracked.insert(
            request,
            TrackedInvocation {
                plugin: plugin.to_string(),
                command: command.to_string(),
                tickets,
            },
        );
    }

    pub(crate) fn has_tracked_invocation(&self, plugin: &str) -> bool {
        self.tracked
            .values()
            .any(|tracked| tracked.plugin == plugin)
    }

    pub(crate) fn take_ticket_failures(&mut self) -> Vec<TicketFailure> {
        std::mem::take(&mut self.ticket_failures)
    }

    pub(crate) fn respond(
        &self,
        plugin: &str,
        id: Value,
        result: Result<Value, RpcError>,
    ) -> Result<(), PluginError> {
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| PluginError::Spawn("plugin host is not running".to_string()))?;
        host.respond(plugin, id, result)
    }

    pub(crate) fn drain_events(&mut self) -> Vec<PluginHostEvent> {
        let mut events = Vec::new();
        if let Some(receiver) = self.events.as_ref() {
            while let Ok(event) = receiver.try_recv() {
                events.push(event);
            }
        }
        for event in &events {
            if let PluginHostEvent::Log { plugin, line } = event {
                self.push_log(plugin, line);
                if line.starts_with(kawi_plugin::NETWORK_WARNING_PREFIX) {
                    self.warnings
                        .entry(plugin.clone())
                        .or_default()
                        .push(line.clone());
                }
            }
        }
        events
    }

    pub(crate) fn plugins(&self) -> &[LoadedPlugin] {
        &self.catalog.plugins
    }

    pub(crate) fn contains(&self, plugin: &str) -> bool {
        self.catalog
            .plugins
            .iter()
            .any(|item| item.manifest.name == plugin)
    }

    pub(crate) fn apply_bindings(&self, keymaps: &mut KeymapResolver) {
        for binding in &self.bindings {
            if keymaps.has_user_prefix_conflict(binding.mode, binding.keys.chords()) {
                continue;
            }
            keymaps.bind(binding.clone());
        }
    }

    pub(crate) fn is_dev(&self, plugin: &str) -> bool {
        self.dev_plugins.contains(plugin)
    }

    pub(crate) fn set_lock(&mut self, lock: PluginLock) {
        self.lock = lock;
    }

    #[cfg(all(test, feature = "wasm"))]
    pub(crate) fn restart(&mut self, plugin: Option<&str>) -> Result<(), PluginError> {
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| PluginError::Spawn("plugin host is not running".to_string()))?;
        match plugin {
            Some(plugin) => host.restart(plugin),
            None => {
                host.restart_all();
                Ok(())
            }
        }
    }

    pub(crate) fn status(&self, plugin: &str) -> Option<PluginStatus> {
        self.host.as_ref()?.status(plugin)
    }

    pub(crate) fn logs(&self, plugin: &str) -> Vec<String> {
        let mut lines = self
            .logs
            .get(plugin)
            .map(|lines| lines.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        for ((denied_plugin, capability), record) in &self.denials {
            if denied_plugin == plugin && record.count > 1 {
                lines.push(format!(
                    "denied {} calls: {}",
                    record.count,
                    capability.name()
                ));
            }
        }
        if let Some(dropped) = self.throttled_messages.get(plugin) {
            lines.push(format!("ui.message rate limited: {dropped} dropped"));
        }
        let counters = self.queue_counters(plugin);
        if counters.queued > 0 || counters.rejected > 0 || counters.dropped > 0 {
            lines.push(format!(
                "queue: {} queued, {} rejected, {} dropped",
                counters.queued, counters.rejected, counters.dropped
            ));
        }
        lines
    }

    pub(crate) fn shutdown(&mut self) {
        self.drop_queues(None, DropReason::Stopped);
        self.tasks.shutdown();
        if let Some(host) = self.host.as_ref() {
            host.shutdown();
        }
    }

    pub(crate) fn sync_tasks(&mut self) {
        let changed = self.tasks.sync_all();
        let Some(host) = self.host.as_ref() else {
            return;
        };
        for plugin in changed {
            host.wake(&plugin);
        }
    }

    pub(crate) fn stop_tasks(&mut self, plugin: &str) {
        self.tasks.stop_plugin(plugin);
    }

    pub(crate) fn discard_task(&mut self, plugin: &str, job: u64) -> Result<(), RpcError> {
        self.tasks.discard(plugin, job)
    }

    pub(crate) fn stop_plugin(&mut self, plugin: &str) {
        self.drop_queues(Some(plugin), DropReason::Stopped);
        self.clear_plugin_timers(plugin);
        self.clear_plugin_variables(plugin);
        self.clear_autocmds(plugin);
        self.tasks.stop_plugin(plugin);
        if let Some(host) = self.host.as_mut() {
            host.stop(plugin);
        }
    }

    pub(crate) fn allows_task(&self, plugin: &str, name: &str) -> bool {
        matches!(
            self.capabilities.scope(plugin, Capability::TaskRun),
            Some(Scope::Tasks(tasks)) if tasks.iter().any(|task| task == name)
        )
    }

    pub(crate) fn task_names(&self, plugin: &str) -> Vec<String> {
        match self.capabilities.scope(plugin, Capability::TaskRun) {
            Some(Scope::Tasks(tasks)) => tasks,
            _ => Vec::new(),
        }
    }

    pub(crate) fn retain_known_plugin_state(&mut self) {
        let known = self
            .catalog
            .plugins
            .iter()
            .map(|plugin| plugin.manifest.name.as_str())
            .collect::<BTreeSet<_>>();
        self.denials
            .retain(|(plugin, _), _| known.contains(plugin.as_str()));
        self.last_message
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.throttled_messages
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.diagnostic_windows
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.logs
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.warnings
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.queues
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.queue_stats
            .retain(|plugin, _| known.contains(plugin.as_str()));
        self.in_flight
            .retain(|plugin| known.contains(plugin.as_str()));
        self.tracked
            .retain(|_, tracked| known.contains(tracked.plugin.as_str()));
        self.busy_messages
            .retain(|plugin, _| known.contains(plugin.as_str()));
    }

    pub(crate) fn push_log(&mut self, plugin: &str, line: &str) {
        let lines = self.logs.entry(plugin.to_string()).or_default();
        if lines.len() >= MAX_LOG_LINES {
            lines.pop_front();
        }
        lines.push_back(line.to_string());
    }
}
