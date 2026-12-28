use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use kawi_plugin::{Capability, PluginError, RpcError, CAPABILITY_DENIED};
use serde_json::Value;

use super::runtime::MESSAGE_THROTTLE;
use super::tickets::{DropReason, TicketFailure, TicketId};
use super::PluginRuntime;

pub(super) const MAX_QUEUED_INVOCATIONS: usize = 4;
pub(super) const MAX_QUEUE_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub(crate) struct QueuedInvocation {
    pub(super) plugin: String,
    pub(super) command: String,
    pub(super) args: Value,
    pub(super) enqueued: Instant,
    pub(super) tickets: Vec<TicketId>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct QueueCounters {
    pub(super) queued: u64,
    pub(super) rejected: u64,
    pub(super) dropped: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct QueueDrop {
    pub(super) plugin: String,
    pub(super) command: String,
    pub(super) active: bool,
}

pub(crate) struct InvocationFinish {
    pub(super) tickets: Vec<TicketId>,
    pub(super) dropped: Vec<QueueDrop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueueOutcome {
    Start,
    Queued { depth: usize },
    Coalesced { depth: usize },
}

impl PluginRuntime {
    pub(crate) fn enqueue_invocation(
        &mut self,
        target: u32,
        args: Value,
        ticket: Option<TicketId>,
    ) -> Result<QueueOutcome, PluginError> {
        let (plugin, command, coalesce) = self.resolved_target(target)?;
        self.ensure_command_allowed(&plugin, &command)?;
        self.ensure_enabled(&plugin)?;
        if !self.in_flight.contains(&plugin) {
            self.in_flight.insert(plugin);
            return Ok(QueueOutcome::Start);
        }
        let depth = self.queues.get(&plugin).map_or(0, VecDeque::len);
        if coalesce && self.has_duplicate(&plugin, &command, &args) {
            if let Some(ticket) = ticket {
                self.attach_ticket(&plugin, &command, &args, ticket);
            }
            return Ok(QueueOutcome::Coalesced { depth });
        }
        self.ensure_queue_capacity(&plugin, depth)?;
        self.push_queued(plugin, command, args, ticket.into_iter().collect());
        Ok(QueueOutcome::Queued {
            depth: depth.saturating_add(1),
        })
    }

    fn attach_ticket(&mut self, plugin: &str, command: &str, args: &Value, ticket: TicketId) {
        let Some(queued) = self.queues.get_mut(plugin).and_then(|queue| {
            queue
                .iter_mut()
                .find(|queued| queued.command == command && &queued.args == args)
        }) else {
            return;
        };
        queued.tickets.push(ticket);
    }

    fn resolved_target(&self, target: u32) -> Result<(String, String, bool), PluginError> {
        self.targets
            .get(target as usize)
            .and_then(Option::as_ref)
            .map(|target| {
                (
                    target.plugin.clone(),
                    target.command.clone(),
                    target.coalesce,
                )
            })
            .ok_or_else(|| PluginError::Spawn("unknown plugin command".to_string()))
    }

    fn ensure_queue_capacity(&mut self, plugin: &str, depth: usize) -> Result<(), PluginError> {
        if depth < MAX_QUEUED_INVOCATIONS {
            return Ok(());
        }
        self.queue_stats
            .entry(plugin.to_string())
            .or_default()
            .rejected += 1;
        Err(PluginError::QueueFull)
    }

    fn has_duplicate(&self, plugin: &str, command: &str, args: &Value) -> bool {
        self.queues.get(plugin).is_some_and(|queue| {
            queue
                .iter()
                .any(|queued| queued.command == command && &queued.args == args)
        })
    }

    fn push_queued(
        &mut self,
        plugin: String,
        command: String,
        args: Value,
        tickets: Vec<TicketId>,
    ) {
        self.queues
            .entry(plugin.clone())
            .or_default()
            .push_back(QueuedInvocation {
                plugin: plugin.clone(),
                command,
                args,
                enqueued: Instant::now(),
                tickets,
            });
        self.queue_stats.entry(plugin).or_default().queued += 1;
    }

    pub(crate) fn accepts_invocation_finish(&self, plugin: &str, request: u64) -> bool {
        if self.tracked.contains_key(&request) || self.stopped_finishes.contains(&request) {
            return true;
        }
        if !self.in_flight.contains(plugin) {
            return false;
        }
        !self.has_tracked_invocation(plugin)
    }

    pub(crate) fn finish_invocation(
        &mut self,
        plugin: &str,
        request: Option<u64>,
        result: &Result<Value, PluginError>,
        reason: DropReason,
    ) -> InvocationFinish {
        self.in_flight.remove(plugin);
        if let Some(request) = request {
            self.stopped_finishes.remove(&request);
        }
        let tickets = request
            .and_then(|request| self.tracked.remove(&request))
            .map(|tracked| tracked.tickets)
            .unwrap_or_default();
        let dropped = if is_transport_failure(result) {
            self.drop_queues(Some(plugin), reason)
        } else {
            Vec::new()
        };
        InvocationFinish { tickets, dropped }
    }

    pub(crate) fn abandon_invocation(&mut self, plugin: &str) {
        self.in_flight.remove(plugin);
    }

    pub(crate) fn is_in_flight(&self, plugin: &str) -> bool {
        self.in_flight.contains(plugin)
    }

    pub(crate) fn take_queued(&mut self, plugin: &str) -> Option<QueuedInvocation> {
        let queued = self.queues.get_mut(plugin)?.pop_front()?;
        if self.queues.get(plugin).is_some_and(VecDeque::is_empty) {
            self.queues.remove(plugin);
        }
        self.in_flight.insert(plugin.to_string());
        Some(queued)
    }

    fn queue_wait(&self) -> Duration {
        self.queue_wait_override.unwrap_or(MAX_QUEUE_WAIT)
    }

    pub(super) fn queue_deadline(&self, now: Instant) -> Option<Duration> {
        let wait = self.queue_wait();
        self.queues
            .values()
            .flatten()
            .map(|queued| (queued.enqueued + wait).saturating_duration_since(now))
            .min()
    }

    pub(crate) fn expire_queued(&mut self) -> Vec<QueueDrop> {
        let now = Instant::now();
        let wait = self.queue_wait();
        let mut dropped = Vec::new();
        let mut failures = Vec::new();
        let mut counts = Vec::new();
        for (plugin, queue) in &mut self.queues {
            let before = queue.len();
            queue.retain(|queued| {
                let keep = now.duration_since(queued.enqueued) < wait;
                if !keep {
                    push_failure(
                        &mut failures,
                        DropReason::QueueWait,
                        plugin,
                        &queued.command,
                        &queued.tickets,
                    );
                    dropped.push(QueueDrop {
                        plugin: plugin.clone(),
                        command: queued.command.clone(),
                        active: false,
                    });
                }
                keep
            });
            let count = before - queue.len();
            if count > 0 {
                counts.push((plugin.clone(), count as u64));
            }
        }
        self.queues.retain(|_, queue| !queue.is_empty());
        for (plugin, count) in counts {
            self.queue_stats.entry(plugin).or_default().dropped += count;
        }
        self.ticket_failures.extend(failures);
        dropped
    }

    pub(crate) fn drop_queues(
        &mut self,
        plugin: Option<&str>,
        reason: DropReason,
    ) -> Vec<QueueDrop> {
        let plugins = self.target_plugins(plugin);
        let mut dropped = Vec::new();
        let mut failures = Vec::new();
        for plugin in plugins {
            let tracked: Vec<u64> = self
                .tracked
                .iter()
                .filter(|(_, tracked)| tracked.plugin == plugin)
                .map(|(request, _)| *request)
                .collect();
            for request in tracked {
                if let Some(tracked) = self.tracked.remove(&request) {
                    if tracked.tickets.is_empty() {
                        self.stopped_finishes.insert(request);
                    }
                    push_failure(
                        &mut failures,
                        reason,
                        &tracked.plugin,
                        &tracked.command,
                        &tracked.tickets,
                    );
                    dropped.push(QueueDrop {
                        plugin: tracked.plugin,
                        command: tracked.command,
                        active: true,
                    });
                }
            }
            self.in_flight.remove(&plugin);
            let Some(mut queue) = self.queues.remove(&plugin) else {
                continue;
            };
            let count = queue.len() as u64;
            for queued in queue.drain(..) {
                push_failure(
                    &mut failures,
                    reason,
                    &queued.plugin,
                    &queued.command,
                    &queued.tickets,
                );
                dropped.push(QueueDrop {
                    plugin: queued.plugin,
                    command: queued.command,
                    active: false,
                });
            }
            self.queue_stats.entry(plugin).or_default().dropped += count;
        }
        self.ticket_failures.extend(failures);
        dropped
    }

    fn target_plugins(&self, plugin: Option<&str>) -> BTreeSet<String> {
        match plugin {
            Some(plugin) => std::iter::once(plugin.to_string()).collect(),
            None => self
                .queues
                .keys()
                .chain(self.in_flight.iter())
                .chain(self.tracked.values().map(|tracked| &tracked.plugin))
                .cloned()
                .collect(),
        }
    }

    pub(crate) fn queue_depth(&self, plugin: &str) -> usize {
        self.queues.get(plugin).map_or(0, VecDeque::len)
    }

    pub(crate) fn queue_counters(&self, plugin: &str) -> QueueCounters {
        self.queue_stats.get(plugin).copied().unwrap_or_default()
    }

    pub(crate) fn command_denied(&self, plugin: &str, command: &str) -> Option<Capability> {
        let target = self
            .targets
            .iter()
            .flatten()
            .find(|target| target.plugin == plugin && target.command == command)?;
        target
            .required
            .iter()
            .copied()
            .find(|capability| !self.has_capability(plugin, *capability))
    }

    pub(crate) fn command_error(&self, plugin: &str, capability: Capability) -> PluginError {
        PluginError::Rpc(self.command_rpc_error(plugin, capability))
    }

    pub(crate) fn command_rpc_error(&self, plugin: &str, capability: Capability) -> RpcError {
        RpcError::capability_denied(
            capability.name(),
            self.request_scope(plugin, capability)
                .filter(|scope| !matches!(scope, kawi_plugin::Scope::Unscoped))
                .map(|scope| serde_json::Value::Object(scope.to_json_object())),
        )
    }

    pub(crate) fn allow_busy_message(&mut self, plugin: &str) -> bool {
        let now = Instant::now();
        if self
            .busy_messages
            .get(plugin)
            .is_some_and(|last| now.duration_since(*last) < MESSAGE_THROTTLE)
        {
            return false;
        }
        self.busy_messages.insert(plugin.to_string(), now);
        true
    }

    fn ensure_command_allowed(&self, plugin: &str, command: &str) -> Result<(), PluginError> {
        match self.command_denied(plugin, command) {
            Some(capability) => Err(self.command_error(plugin, capability)),
            None => Ok(()),
        }
    }

    fn ensure_enabled(&self, plugin: &str) -> Result<(), PluginError> {
        if matches!(
            self.status(plugin),
            Some(kawi_plugin::PluginStatus::Disabled)
        ) {
            return Err(PluginError::Disabled);
        }
        Ok(())
    }
}

fn is_transport_failure(result: &Result<Value, PluginError>) -> bool {
    matches!(
        result,
        Err(PluginError::Spawn(_))
            | Err(PluginError::Timeout)
            | Err(PluginError::WorkerStopped)
            | Err(PluginError::Trap(_))
            | Err(PluginError::Protocol(_))
            | Err(PluginError::Initialize(_))
            | Err(PluginError::Restart)
            | Err(PluginError::Shutdown)
    )
}

pub(super) fn capability_from_error(error: &PluginError) -> Option<Capability> {
    let PluginError::Rpc(error) = error else {
        return None;
    };
    if error.code != CAPABILITY_DENIED {
        return None;
    }
    error
        .data
        .as_ref()?
        .get("capability")?
        .as_str()
        .and_then(Capability::parse)
}

fn push_failure(
    failures: &mut Vec<TicketFailure>,
    reason: DropReason,
    plugin: &str,
    command: &str,
    tickets: &[TicketId],
) {
    if tickets.is_empty() {
        return;
    }
    failures.push(TicketFailure {
        plugin: plugin.to_string(),
        command: command.to_string(),
        tickets: tickets.to_vec(),
        reason,
    });
}
