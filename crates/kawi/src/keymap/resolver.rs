use std::time::{Duration, Instant};

use super::binding::{Binding, KeyContext, ResolvedCommand};
use super::chord::{KeyChord, KeySequence};
use super::declaration::BindingOwner;
use super::registry::{EffectiveIndex, KeymapRegistry, PendingPolicy};

use crate::command::CommandRegistry;

pub(crate) const DEFAULT_MAP_TIMEOUT: Duration = Duration::from_millis(1000);

mod input;
mod queries;

pub(crate) use input::InputModifiers;
use input::{is_cancel_key, timed_policy, ModifierInput};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ResolveOutcome {
    Passthrough,
    Pending,
    Command {
        command: ResolvedCommand,
        modifiers: InputModifiers,
    },
    Fallback(Vec<KeyChord>),
    Consumed,
}

pub(crate) struct KeymapResolver {
    registry: KeymapRegistry,
    pending: Vec<KeyChord>,
    pending_context: Option<KeyContext>,
    pending_since: Option<Instant>,
    modifiers: InputModifiers,
    timeout: Duration,
}

impl KeymapResolver {
    pub(crate) fn new(commands: &CommandRegistry) -> Self {
        Self {
            registry: KeymapRegistry::new(commands),
            pending: Vec::new(),
            pending_context: None,
            pending_since: None,
            modifiers: InputModifiers::default(),
            timeout: DEFAULT_MAP_TIMEOUT,
        }
    }

    pub(crate) fn effective(&self) -> &EffectiveIndex {
        self.registry.effective()
    }

    pub(crate) fn bindings(&self) -> Vec<&Binding> {
        self.registry.configured_bindings()
    }

    pub(crate) fn revision(&self) -> u64 {
        self.registry.revision()
    }

    pub(crate) fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub(crate) fn set_leaders(&mut self, commands: &CommandRegistry, leaders: Vec<KeyChord>) {
        let before = self.revision();
        self.registry.set_leaders(commands, leaders);
        self.clear_if_changed(before);
    }

    pub(crate) fn bind(
        &mut self,
        commands: &CommandRegistry,
        owner: BindingOwner,
        binding: Binding,
    ) {
        let before = self.revision();
        self.registry.bind(commands, owner, binding);
        self.clear_if_changed(before);
    }

    pub(crate) fn unbind(
        &mut self,
        commands: &CommandRegistry,
        owner: &BindingOwner,
        mode: KeyContext,
        keys: &KeySequence,
    ) {
        let before = self.revision();
        self.registry.unbind(commands, owner, mode, keys);
        self.clear_if_changed(before);
    }

    pub(crate) fn remove_plugin(&mut self, commands: &CommandRegistry, plugin: &str) {
        let before = self.revision();
        self.registry.remove_plugin(commands, plugin);
        self.clear_if_changed(before);
    }

    pub(crate) fn replace_bindings(
        &mut self,
        commands: &CommandRegistry,
        owner: BindingOwner,
        bindings: Vec<Binding>,
    ) {
        let before = self.revision();
        self.registry.replace_bindings(commands, owner, bindings);
        self.clear_if_changed(before);
    }

    pub(crate) fn feed(
        &mut self,
        key: KeyChord,
        context: KeyContext,
        now: Instant,
    ) -> ResolveOutcome {
        if self
            .pending_context
            .is_some_and(|pending| pending != context)
        {
            self.clear_pending();
        }
        if self.pending.is_empty() && self.pending_context.is_none() {
            if context != KeyContext::Insert {
                match self.modifiers.consume(key) {
                    ModifierInput::Buffered => return ResolveOutcome::Pending,
                    ModifierInput::Invalid => return ResolveOutcome::Consumed,
                    ModifierInput::Key => {}
                }
            }
            if is_cancel_key(key) && !self.modifiers.is_empty() {
                self.clear_pending();
                return ResolveOutcome::Consumed;
            }
        } else if is_cancel_key(key) {
            self.clear_pending();
            return ResolveOutcome::Consumed;
        }
        self.resolve_key(key, context, now)
    }

    fn resolve_key(&mut self, key: KeyChord, context: KeyContext, now: Instant) -> ResolveOutcome {
        let mut candidate = self.pending.clone();
        candidate.push(key);
        if let Some(node) = self.registry.effective().prefix(context, &candidate) {
            if let Some(binding) = &node.binding {
                if node.children().is_empty() {
                    let command = binding.clone().into();
                    let modifiers = self.take_modifiers();
                    self.clear_sequence();
                    return ResolveOutcome::Command { command, modifiers };
                }
            }
            self.pending_context = Some(context);
            self.pending = candidate;
            self.pending_since = timed_policy(node.policy).then_some(now);
            return ResolveOutcome::Pending;
        }
        if self.pending.is_empty() {
            if self.modifiers.is_empty() {
                return ResolveOutcome::Passthrough;
            }
            return ResolveOutcome::Fallback(std::mem::take(&mut self.modifiers).raw);
        }
        let Some(node) = self
            .registry
            .effective()
            .prefix(context, self.pending.as_slice())
        else {
            let keys = self.take_fallback_keys();
            return ResolveOutcome::Fallback(keys);
        };
        match node.policy {
            PendingPolicy::TimeoutExact => match &node.binding {
                Some(binding) => {
                    let command = binding.clone().into();
                    let modifiers = self.take_modifiers();
                    self.clear_sequence();
                    ResolveOutcome::Command { command, modifiers }
                }
                None => ResolveOutcome::Fallback(self.take_fallback_keys()),
            },
            PendingPolicy::Hold | PendingPolicy::Immediate => {
                self.clear_pending();
                ResolveOutcome::Consumed
            }
            PendingPolicy::TimeoutFallback => ResolveOutcome::Fallback(self.take_fallback_keys()),
        }
    }
}
