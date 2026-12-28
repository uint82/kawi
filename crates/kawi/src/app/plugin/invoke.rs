use std::collections::BTreeSet;
use std::time::Instant;

use anyhow::Result;
use kawi_plugin::PluginError;
use serde_json::Value;

use super::super::diagnostic::DiagnosticSource;
use super::super::{App, KeyPluginWait, FRAME_INTERVAL};
use super::queue::{capability_from_error, QueueDrop, QueueOutcome};
use super::text::sanitize;

impl App {
    pub(crate) fn run_plugin_command(
        &mut self,
        target: u32,
        args: Option<toml::Value>,
    ) -> Result<bool> {
        let Some((plugin, command)) = self
            .plugins
            .target(target)
            .map(|(plugin, command)| (plugin.to_string(), command.to_string()))
        else {
            self.show_source_failure(
                DiagnosticSource::Plugin,
                "Unknown plugin command".to_string(),
            );
            return Ok(false);
        };
        let args = match args {
            Some(args) => match serde_json::to_value(args) {
                Ok(args) => args,
                Err(error) => {
                    self.show_source_failure(
                        DiagnosticSource::Plugin,
                        format!("{plugin}.{command}: {error}"),
                    );
                    return Ok(false);
                }
            },
            None => Value::Null,
        };
        let scheduled = match self.plugins.enqueue_invocation(target, args.clone()) {
            Ok(QueueOutcome::Start) => {
                self.dispatch_plugin_command(&plugin, &command, args);
                true
            }
            Ok(QueueOutcome::Queued { depth } | QueueOutcome::Coalesced { depth }) => {
                if self.plugins.allow_busy_message(&plugin) {
                    self.show_message(format!("{}: busy, {} queued", sanitize(&plugin), depth));
                }
                true
            }
            Err(error) => {
                self.handle_plugin_invocation_error(&plugin, &command, &error);
                false
            }
        };
        if scheduled {
            self.track_key_plugin_wait(&plugin);
        }
        Ok(false)
    }

    pub(super) fn track_key_plugin_wait(&mut self, plugin: &str) {
        if !self.key_input || !self.plugins.is_in_flight(plugin) {
            return;
        }
        let deadline = Instant::now() + FRAME_INTERVAL;
        let wait = self.key_plugin_wait.get_or_insert_with(|| KeyPluginWait {
            plugins: BTreeSet::new(),
            deadline,
        });
        wait.plugins.insert(plugin.to_string());
        wait.deadline = wait.deadline.min(deadline);
    }

    pub(crate) fn wait_for_key_plugin_command(&mut self) -> Result<bool> {
        let mut redraw = false;
        loop {
            let remaining = {
                let Some(wait) = self.key_plugin_wait.as_mut() else {
                    return Ok(redraw);
                };
                let plugins = &self.plugins;
                wait.plugins.retain(|plugin| plugins.is_in_flight(plugin));
                let now = Instant::now();
                if wait.plugins.is_empty() || now >= wait.deadline {
                    None
                } else {
                    Some(wait.deadline.saturating_duration_since(now))
                }
            };
            let Some(remaining) = remaining else {
                self.key_plugin_wait = None;
                return Ok(redraw);
            };
            self.events.wait_timeout(remaining)?;
            redraw |= self.poll_plugins();
        }
    }

    pub(super) fn dispatch_plugin_command(&mut self, plugin: &str, command: &str, args: Value) {
        let context = self.plugin_context();
        if let Err(error) = self.plugins.invoke_named(plugin, command, args, context) {
            let failed = Err(error.clone());
            let dropped = self.plugins.finish_invocation(plugin, &failed);
            self.log_queue_drops(&dropped, "plugin unavailable");
            self.handle_plugin_invocation_error(plugin, command, &error);
            self.advance_plugin_queue(plugin);
        }
    }

    pub(super) fn advance_plugin_queue(&mut self, plugin: &str) {
        let dropped = self.plugins.expire_queued();
        self.log_queue_drops(&dropped, "queue wait exceeded");
        loop {
            let Some(queued) = self.plugins.take_queued(plugin) else {
                return;
            };
            if let Some(capability) = self.plugins.command_denied(&queued.plugin, &queued.command) {
                let error = self.plugins.command_error(&queued.plugin, capability);
                self.handle_plugin_invocation_error(&queued.plugin, &queued.command, &error);
                self.plugins.abandon_invocation(&queued.plugin);
                continue;
            }
            self.dispatch_plugin_command(&queued.plugin, &queued.command, queued.args);
            return;
        }
    }

    pub(super) fn handle_plugin_invocation_error(
        &mut self,
        plugin: &str,
        command: &str,
        error: &PluginError,
    ) {
        if let Some(capability) = capability_from_error(error) {
            let first = self.plugins.record_denial(plugin, capability);
            if first {
                self.show_source_failure(
                    DiagnosticSource::Plugin,
                    format!(
                        "{}: capability denied: {}",
                        sanitize(plugin),
                        capability.name()
                    ),
                );
            }
            return;
        }
        let label = if command.is_empty() {
            plugin.to_string()
        } else {
            format!("{plugin}.{command}")
        };
        self.show_source_failure(
            DiagnosticSource::Plugin,
            format!("{}: {}", sanitize(&label), sanitize(&error.to_string())),
        );
    }

    pub(super) fn log_queue_drops(&mut self, drops: &[QueueDrop], reason: &str) {
        for drop in drops {
            self.plugins.push_log(
                &drop.plugin,
                &format!(
                    "queued command dropped: {} ({reason})",
                    sanitize(&drop.command)
                ),
            );
        }
    }
}
