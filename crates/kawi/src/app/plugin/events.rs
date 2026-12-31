use kawi_plugin::{
    host_method_mutates, is_interactive_host_method, PluginHostEvent, PluginMemoryStats,
    PluginStatus, ProcessJobParams, RpcError, TaskJobParams,
};

use std::collections::BTreeMap;
use std::time::Instant;

use super::super::App;
use super::tickets::DropReason;

const OVERLAY_WAIT_METHOD: &str = "ui.overlay_wait";

impl App {
    pub(crate) fn poll_plugins(&mut self) -> bool {
        let dropped = self.plugins.expire_queued();
        self.log_queue_drops(&dropped, DropReason::QueueWait);
        let mut redraw = self.drain_plugin_ticket_failures();
        let events = self.plugins.drain_events();
        for event in events {
            redraw |= self.handle_plugin_event(event);
            self.sync_plugin_memory();
        }
        if self.plugins.retry_job_callbacks() > 0 {
            redraw = true;
        }
        self.plugins.flush_activation_events();
        let focus = self
            .is_editor_focused()
            .then(|| (self.windows.active(), self.editor.buffer_number() as u64));
        self.plugins
            .sync_plugin_state(&mut self.editor, &mut self.problems, &self.windows, focus);
        self.plugins.dispatch_due_timers(Instant::now());
        redraw |= self.plugin_decorations.rebase(&self.editor);
        self.plugin_decorations.retain_live(&self.editor);
        redraw |= self.drain_plugin_ticket_failures();
        redraw
    }

    pub(crate) fn plugin_memory_stats(&self) -> BTreeMap<String, PluginMemoryStats> {
        self.sync_plugin_memory();
        self.plugins
            .host
            .as_ref()
            .map(kawi_plugin::PluginHost::memory_stats)
            .unwrap_or_default()
    }

    pub(crate) fn sync_plugin_memory(&self) {
        let Some(host) = self.plugins.host.as_ref() else {
            return;
        };
        let bytes = self.plugin_overlays.bytes_by_plugin();
        for plugin in host.plugins() {
            host.set_overlay_bytes(plugin, bytes.get(plugin).copied().unwrap_or(0));
        }
    }

    pub(super) fn handle_plugin_event(&mut self, event: PluginHostEvent) -> bool {
        match event {
            PluginHostEvent::HostRequest {
                plugin,
                id,
                method,
                params,
            } => self.handle_plugin_host_request(&plugin, id, &method, params),
            PluginHostEvent::InvocationFinished {
                plugin,
                request,
                result,
            } => {
                if !self.plugins.accepts_invocation_finish(&plugin, request) {
                    return false;
                }
                let finish = self.plugins.finish_invocation(
                    &plugin,
                    Some(request),
                    &result,
                    DropReason::Restarted,
                );
                self.log_queue_drops(&finish.dropped, DropReason::Restarted);
                let mut redraw = if let Err(error) = &result {
                    self.report_plugin_command_failure(&plugin, "", error, &finish.tickets)
                } else {
                    self.synthetic.resolve_tickets(&finish.tickets);
                    false
                };
                redraw |= self.drain_plugin_ticket_failures();
                redraw |= self.advance_plugin_queue(&plugin);
                redraw
            }
            PluginHostEvent::StatusChanged { plugin, status } => {
                if matches!(
                    status,
                    PluginStatus::Stopped
                        | PluginStatus::Backoff { .. }
                        | PluginStatus::Disabled
                        | PluginStatus::Error(_)
                ) {
                    let dropped = self.plugins.drop_queues(Some(&plugin), DropReason::Stopped);
                    self.log_queue_drops(&dropped, DropReason::Stopped);
                    self.drain_plugin_ticket_failures();
                    self.plugins.stop_jobs(&plugin);
                    self.plugins.stop_tasks(&plugin);
                    self.plugins
                        .clear_runtime_keymaps(&plugin, &self.commands, &mut self.keymaps);
                    self.plugins.clear_runtime_commands(
                        &plugin,
                        &mut self.commands,
                        &mut self.keymaps,
                    );
                    self.plugins.clear_autocmds(&plugin);
                    self.plugins.clear_plugin_state(&plugin);
                    self.close_plugin_buffers(&plugin);
                    self.plugin_decorations.remove_plugin(&plugin);
                    self.plugin_statusline.remove_plugin(&plugin);
                    self.problems.clear_plugin(&plugin);
                    if self.plugin_panel.remove_plugin(&plugin) {
                        self.sync_plugin_panel_size();
                    }
                    for (stopped, request) in self.plugin_ui.remove_plugin(&plugin) {
                        let _ = self.plugins.respond(
                            &stopped,
                            request,
                            Err(RpcError::unavailable("plugin stopped")),
                        );
                    }
                    for waiter in self.plugin_overlays.remove_plugin(&plugin) {
                        let _ = self.plugins.respond(
                            &waiter.plugin,
                            waiter.request,
                            Err(RpcError::unavailable("plugin stopped")),
                        );
                    }
                }
                true
            }
            PluginHostEvent::CapabilityRequired { plugin, capability } => {
                if !self.plugins.has_capability(&plugin, capability) {
                    self.plugins.record_denial(&plugin, capability);
                }
                false
            }
            PluginHostEvent::JobEvent {
                plugin,
                event,
                payload,
            } => {
                let _ = self.plugins.notify_job(&plugin, &event, payload);
                false
            }
            PluginHostEvent::JobReady { plugin, job } => {
                matches!(
                    self.plugins.notify_job_ready(&plugin, job),
                    Ok(kawi_plugin::NotifyOutcome::Queued)
                )
            }
            PluginHostEvent::Log { .. } | PluginHostEvent::Flush(_) => false,
        }
    }

    fn close_plugin_buffers(&mut self, plugin: &str) {
        let buffers = self.plugins.take_owned_buffers(plugin);
        if buffers.is_empty() {
            return;
        }
        for buffer in buffers {
            let Ok(number) = usize::try_from(buffer) else {
                continue;
            };
            if let Err(error) = self.editor.close_buffer(number, true) {
                self.plugins
                    .push_log(plugin, &format!("buffer {buffer} close failed: {error:?}"));
            }
        }
        self.reconcile_unlisted_buffers();
    }

    pub(super) fn handle_plugin_host_request(
        &mut self,
        plugin: &str,
        id: serde_json::Value,
        method: &str,
        params: serde_json::Value,
    ) -> bool {
        if id.is_null() && matches!(method, "process.cancel" | "task.discard") {
            self.handle_internal_host_request(plugin, method, params);
            return false;
        }
        if let Some(capability) = self.plugins.denied_capability(plugin, method) {
            self.plugins.record_denial(plugin, capability);
            if !id.is_null() {
                let error = self.plugins.capability_error(plugin, capability);
                let _ = self.plugins.respond(plugin, id, Err(error));
            }
            return false;
        }
        self.handle_authorized_request(plugin, id, method, params)
    }

    fn handle_internal_host_request(
        &mut self,
        plugin: &str,
        method: &str,
        params: serde_json::Value,
    ) {
        match method {
            "process.cancel" => {
                let Ok(params) = serde_json::from_value::<ProcessJobParams>(params) else {
                    return;
                };
                let _ = self.plugins.cancel_job(plugin, params);
            }
            "task.discard" => {
                let Ok(params) = serde_json::from_value::<TaskJobParams>(params) else {
                    return;
                };
                let _ = self.plugins.discard_task(plugin, params.job);
            }
            _ => {}
        }
    }

    fn handle_authorized_request(
        &mut self,
        plugin: &str,
        id: serde_json::Value,
        method: &str,
        params: serde_json::Value,
    ) -> bool {
        if method == "ui.message" && !self.plugins.allow_message(plugin) {
            if !id.is_null() {
                let _ = self
                    .plugins
                    .respond(plugin, id, Ok(serde_json::Value::Null));
            }
            return false;
        }
        let redraw = host_method_mutates(method) && method != OVERLAY_WAIT_METHOD;
        if matches!(
            method,
            "editor.apply_edit" | "editor.execute" | "buffer.apply_edit"
        ) {
            self.editor
                .set_change_origin(kawi_buffer::BufferChangeOrigin::Plugin(plugin.to_string()));
        }
        if is_interactive_host_method(method) {
            if let Some(result) = self.handle_plugin_prompt_request(plugin, &id, method, params) {
                if !id.is_null() {
                    let _ = self.plugins.respond(plugin, id, result);
                }
            } else if self.synthetic.is_active() && self.plugins.has_tracked_invocation(plugin) {
                self.handoff_synthetic_input();
                return true;
            }
            return redraw;
        }
        let result = self.handle_plugin_request(plugin, method, params);
        self.editor
            .set_change_origin(kawi_buffer::BufferChangeOrigin::User);
        if !id.is_null() {
            let _ = self.plugins.respond(plugin, id, result);
        }
        redraw
    }
}
