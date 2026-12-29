use std::time::{Duration, Instant};

#[cfg(test)]
use super::super::binding::Binding;
use super::super::binding::{BindingSource, KeyContext};
use super::super::chord::{KeyChord, KeySequence};
use super::super::declaration::BindingOwner;
use super::super::registry::PendingPolicy;
use super::{InputModifiers, KeymapResolver, ResolveOutcome};

impl KeymapResolver {
    pub(crate) fn take_timeout(&mut self, now: Instant) -> Option<ResolveOutcome> {
        let since = self.pending_since?;
        if now.duration_since(since) < self.timeout {
            return None;
        }
        let context = self.pending_context?;
        let node = self.registry.effective().prefix(context, &self.pending)?;
        let outcome = match node.policy {
            PendingPolicy::TimeoutExact => match &node.binding {
                Some(binding) => {
                    let command = binding.clone().into();
                    let modifiers = self.take_modifiers();
                    self.clear_sequence();
                    ResolveOutcome::Command { command, modifiers }
                }
                None => ResolveOutcome::Fallback(self.take_fallback_keys()),
            },
            PendingPolicy::TimeoutFallback => ResolveOutcome::Fallback(self.take_fallback_keys()),
            PendingPolicy::Hold | PendingPolicy::Immediate => return None,
        };
        Some(outcome)
    }

    pub(crate) fn timeout_in(&self, now: Instant) -> Option<Duration> {
        let since = self.pending_since?;
        Some(self.timeout.saturating_sub(now.duration_since(since)))
    }

    pub(crate) fn pending_text(&self) -> Option<String> {
        let chords = self
            .modifiers
            .raw
            .iter()
            .chain(&self.pending)
            .copied()
            .collect::<Vec<_>>();
        (!chords.is_empty()).then(|| KeySequence::from_chords(chords).to_string())
    }

    pub(crate) fn pending_chords(&self) -> &[KeyChord] {
        &self.pending
    }

    #[cfg(test)]
    pub(crate) fn modifiers(&self) -> &InputModifiers {
        &self.modifiers
    }

    pub(crate) fn has_modifiers(&self) -> bool {
        !self.modifiers.is_empty()
    }

    pub(crate) fn awaits_register(&self) -> bool {
        self.modifiers.awaits_register()
    }

    pub(crate) fn is_pending_or_prefix(&self, context: KeyContext, key: KeyChord) -> bool {
        !self.modifiers.is_empty()
            || self.pending_context == Some(context)
            || !self.pending.is_empty()
            || self.registry.effective().prefix(context, &[key]).is_some()
    }

    pub(crate) fn clear_pending(&mut self) {
        self.clear_sequence();
        self.modifiers = InputModifiers::default();
    }

    pub(crate) fn pending_context(&self) -> Option<KeyContext> {
        self.pending_context
    }

    #[cfg(test)]
    pub(crate) fn binding_at(&self, mode: KeyContext, keys: &[KeyChord]) -> Option<&Binding> {
        self.registry.effective().exact(mode, keys)
    }

    pub(crate) fn owner_at(&self, mode: KeyContext, keys: &[KeyChord]) -> Option<&BindingOwner> {
        self.registry.owner_at(mode, keys)
    }

    pub(crate) fn has_user_binding(&self, mode: KeyContext, keys: &[KeyChord]) -> bool {
        self.registry
            .effective()
            .exact(mode, keys)
            .is_some_and(|binding| binding.source == BindingSource::User)
    }

    pub(super) fn clear_sequence(&mut self) {
        self.pending.clear();
        self.pending_context = None;
        self.pending_since = None;
    }

    pub(super) fn clear_if_changed(&mut self, before: u64) {
        if self.revision() != before {
            self.clear_pending();
        }
    }

    pub(super) fn take_modifiers(&mut self) -> InputModifiers {
        std::mem::take(&mut self.modifiers)
    }

    pub(super) fn take_fallback_keys(&mut self) -> Vec<KeyChord> {
        let mut keys = std::mem::take(&mut self.modifiers).raw;
        keys.append(&mut self.pending);
        self.pending_context = None;
        self.pending_since = None;
        keys
    }
}
