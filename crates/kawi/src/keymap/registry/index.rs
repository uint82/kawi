use std::collections::HashMap;

use super::super::binding::{Binding, BindingSource, KeyContext};
use super::super::chord::KeyChord;
use super::super::declaration::Declaration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingPolicy {
    Immediate,
    TimeoutExact,
    Hold,
    TimeoutFallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaskReason {
    HigherLayer,
    LaterDeclaration,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MaskedEntry {
    pub(crate) declaration: Declaration,
    pub(crate) shadowed_by: Declaration,
    pub(crate) reason: MaskReason,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PrefixNode {
    pub(crate) binding: Option<Binding>,
    pub(crate) label: String,
    pub(crate) source: BindingSource,
    pub(crate) policy: PendingPolicy,
    pub(super) children: Vec<KeyChord>,
}

impl PrefixNode {
    pub(crate) fn children(&self) -> &[KeyChord] {
        &self.children
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate<'a> {
    pub(crate) keys: Vec<KeyChord>,
    pub(crate) binding: Option<&'a Binding>,
    pub(crate) description: &'a str,
    pub(crate) source: BindingSource,
}

#[derive(Default)]
pub(super) struct ContextIndex {
    pub(super) nodes: HashMap<Vec<KeyChord>, PrefixNode>,
    pub(super) root_children: Vec<KeyChord>,
}

pub(crate) struct EffectiveIndex {
    #[cfg(test)]
    revision: u64,
    contexts: [ContextIndex; 3],
    #[cfg(test)]
    masks: Vec<MaskedEntry>,
}

impl EffectiveIndex {
    pub(super) fn from_parts(
        _revision: u64,
        contexts: [ContextIndex; 3],
        _masks: Vec<MaskedEntry>,
    ) -> Self {
        #[cfg(test)]
        {
            Self {
                revision: _revision,
                contexts,
                masks: _masks,
            }
        }
        #[cfg(not(test))]
        {
            Self { contexts }
        }
    }

    #[cfg(test)]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn exact(&self, context: KeyContext, keys: &[KeyChord]) -> Option<&Binding> {
        self.contexts[context_slot(context)]
            .nodes
            .get(keys)?
            .binding
            .as_ref()
    }

    pub(crate) fn prefix(&self, context: KeyContext, keys: &[KeyChord]) -> Option<&PrefixNode> {
        self.contexts[context_slot(context)].nodes.get(keys)
    }

    #[cfg(test)]
    pub(crate) fn has_prefix(&self, context: KeyContext, keys: &[KeyChord]) -> bool {
        let index = &self.contexts[context_slot(context)];
        if keys.is_empty() {
            !index.root_children.is_empty()
        } else {
            index.nodes.contains_key(keys)
        }
    }

    #[cfg(test)]
    pub(crate) fn has_longer(&self, context: KeyContext, keys: &[KeyChord]) -> bool {
        let index = &self.contexts[context_slot(context)];
        if keys.is_empty() {
            !index.root_children.is_empty()
        } else {
            index
                .nodes
                .get(keys)
                .is_some_and(|node| !node.children.is_empty())
        }
    }

    #[cfg(test)]
    pub(crate) fn masked(&self) -> &[MaskedEntry] {
        &self.masks
    }

    pub(crate) fn candidates(
        &self,
        context: KeyContext,
        prefix: &[KeyChord],
    ) -> Vec<Candidate<'_>> {
        let index = &self.contexts[context_slot(context)];
        let Some(children) = index.children(prefix) else {
            return Vec::new();
        };
        let mut candidates = Vec::new();
        for &chord in children {
            let mut keys = prefix.to_vec();
            keys.push(chord);
            let Some(node) = index.nodes.get(&keys) else {
                continue;
            };
            match &node.binding {
                Some(binding) => {
                    push_target_candidate(&mut candidates, chord, binding, &node.label)
                }
                None => candidates.push(Candidate {
                    keys: vec![chord],
                    binding: None,
                    description: &node.label,
                    source: node.source,
                }),
            }
        }
        candidates
    }
}

impl Default for EffectiveIndex {
    fn default() -> Self {
        #[cfg(test)]
        {
            Self {
                revision: 0,
                contexts: std::array::from_fn(|_| ContextIndex::default()),
                masks: Vec::new(),
            }
        }
        #[cfg(not(test))]
        {
            Self {
                contexts: std::array::from_fn(|_| ContextIndex::default()),
            }
        }
    }
}

impl ContextIndex {
    fn children(&self, prefix: &[KeyChord]) -> Option<&[KeyChord]> {
        if prefix.is_empty() {
            Some(&self.root_children)
        } else {
            self.nodes.get(prefix).map(|node| node.children.as_slice())
        }
    }
}

fn push_target_candidate<'a>(
    candidates: &mut Vec<Candidate<'a>>,
    chord: KeyChord,
    binding: &'a Binding,
    description: &'a str,
) {
    if let Some(existing) = candidates.iter_mut().find(|candidate| {
        candidate
            .binding
            .is_some_and(|target| same_target(target, binding))
    }) {
        existing.keys.push(chord);
        return;
    }
    candidates.push(Candidate {
        keys: vec![chord],
        binding: Some(binding),
        description,
        source: binding.source,
    });
}

fn same_target(left: &Binding, right: &Binding) -> bool {
    left.command == right.command && left.args == right.args
}

pub(super) fn context_slot(context: KeyContext) -> usize {
    match context {
        KeyContext::Normal => 0,
        KeyContext::Insert => 1,
        KeyContext::Visual => 2,
    }
}

pub(super) fn context_slots() -> [ContextIndex; 3] {
    std::array::from_fn(|_| ContextIndex::default())
}
