use std::collections::BTreeSet;
use std::time::Instant;

use anyhow::Result;
use kawi_plugin::PluginError;
use serde_json::Value;

use super::super::diagnostic::DiagnosticSource;
use super::super::{App, KeyPluginWait, FRAME_INTERVAL};
use super::queue::{capability_from_error, QueueDrop, QueueOutcome};
use super::text::sanitize;
use super::tickets::DropReason;
use super::TicketId;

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
            self.fail_current_synthetic_dispatch();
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
                    self.fail_current_synthetic_dispatch();
                    return Ok(false);
                }
            },
            None => Value::Null,
        };
        let ticket = self.synthetic.reserve_ticket();
        let scheduled = match self
            .plugins
            .enqueue_invocation(target, args.clone(), ticket)
        {
            Ok(QueueOutcome::Start) => {
                if let Some(ticket) = ticket {
                    self.synthetic.accept_ticket(ticket);
                }
                self.dispatch_plugin_command(&plugin, &command, args, ticket.into_iter().collect());
                true
            }
            Ok(QueueOutcome::Queued { depth } | QueueOutcome::Coalesced { depth }) => {
                if let Some(ticket) = ticket {
                    self.synthetic.accept_ticket(ticket);
                }
                if self.plugins.allow_busy_message(&plugin) {
                    self.show_message(format!("{}: busy, {} queued", sanitize(&plugin), depth));
                }
                true
            }
            Err(error) => {
                self.report_plugin_command_failure(&plugin, &command, &error, &[]);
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

    pub(super) fn dispatch_plugin_command(
        &mut self,
        plugin: &str,
        command: &str,
        args: Value,
        tickets: Vec<TicketId>,
    ) -> bool {
        let context = self.plugin_context();
        let error = match self.plugins.invoke_named(plugin, command, args, context) {
            Ok(request) => {
                self.plugins
                    .track_invocation(request, plugin, command, tickets);
                return false;
            }
            Err(error) => error,
        };
        let failed = Err(error.clone());
        let finish = self
            .plugins
            .finish_invocation(plugin, None, &failed, DropReason::Unavailable);
        self.log_queue_drops(&finish.dropped, DropReason::Unavailable);
        let mut redraw = self.report_plugin_command_failure(plugin, command, &error, &tickets);
        redraw |= self.drain_plugin_ticket_failures();
        redraw |= self.advance_plugin_queue(plugin);
        redraw
    }

    pub(super) fn advance_plugin_queue(&mut self, plugin: &str) -> bool {
        let dropped = self.plugins.expire_queued();
        self.log_queue_drops(&dropped, DropReason::QueueWait);
        let mut redraw = self.drain_plugin_ticket_failures();
        loop {
            let Some(queued) = self.plugins.take_queued(plugin) else {
                return redraw;
            };
            if let Some(capability) = self.plugins.command_denied(&queued.plugin, &queued.command) {
                let error = self.plugins.command_error(&queued.plugin, capability);
                redraw |= self.report_plugin_command_failure(
                    &queued.plugin,
                    &queued.command,
                    &error,
                    &queued.tickets,
                );
                self.plugins.abandon_invocation(&queued.plugin);
                continue;
            }
            redraw |= self.dispatch_plugin_command(
                &queued.plugin,
                &queued.command,
                queued.args,
                queued.tickets,
            );
            return redraw;
        }
    }

    pub(super) fn report_plugin_command_failure(
        &mut self,
        plugin: &str,
        command: &str,
        error: &PluginError,
        tickets: &[TicketId],
    ) -> bool {
        let shown = self.handle_plugin_invocation_error(plugin, command, error);
        let stops = self.synthetic.fail_tickets(tickets)
            || (tickets.is_empty() && self.synthetic.is_collecting());
        if !stops {
            return shown;
        }
        if !shown {
            self.show_source_failure(
                DiagnosticSource::Plugin,
                plugin_command_error(plugin, command, error),
            );
        }
        self.stop_synthetic_input();
        true
    }

    pub(super) fn handle_plugin_invocation_error(
        &mut self,
        plugin: &str,
        command: &str,
        error: &PluginError,
    ) -> bool {
        if let Some(capability) = capability_from_error(error) {
            let first = self.plugins.record_denial(plugin, capability);
            if !first {
                return false;
            }
        }
        self.show_source_failure(
            DiagnosticSource::Plugin,
            plugin_command_error(plugin, command, error),
        );
        true
    }

    pub(super) fn log_queue_drops(&mut self, drops: &[QueueDrop], reason: DropReason) {
        for drop in drops {
            let label = if drop.active {
                "command dropped"
            } else {
                "queued command dropped"
            };
            self.plugins.push_log(
                &drop.plugin,
                &format!("{label}: {} ({})", sanitize(&drop.command), reason.label()),
            );
        }
    }
}

fn plugin_command_error(plugin: &str, command: &str, error: &PluginError) -> String {
    if let Some(capability) = capability_from_error(error) {
        return format!(
            "{}: capability denied: {}; add it under [capabilities]",
            sanitize(plugin),
            capability.name()
        );
    }
    let label = if command.is_empty() {
        plugin.to_string()
    } else {
        format!("{plugin}.{command}")
    };
    format!("{}: {}", sanitize(&label), sanitize(&error.to_string()))
}

#[cfg(test)]
mod tests {
    use kawi_plugin::{RpcError, CAPABILITY_DENIED};
    use serde_json::json;

    use super::*;

    #[test]
    fn plugin_command_error_points_to_the_manifest() {
        let error = PluginError::Rpc(RpcError {
            code: CAPABILITY_DENIED,
            message: "capability denied: editor.write".to_string(),
            data: Some(json!({ "capability": "editor.write" })),
        });
        assert_eq!(
            plugin_command_error("probe", "replace", &error),
            "probe: capability denied: editor.write; add it under [capabilities]"
        );
    }
}
