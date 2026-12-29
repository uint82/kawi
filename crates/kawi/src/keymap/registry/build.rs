use std::collections::HashMap;

use super::super::binding::{binding_description, Binding, BindingSource, KeyContext};
use super::super::chord::{KeyChord, KeySequence};
use super::super::declaration::{BindingOwner, Declaration, GroupLabel};
use super::index::{
    context_slot, context_slots, ContextIndex, EffectiveIndex, MaskReason, MaskedEntry,
    PendingPolicy, PrefixNode,
};
use crate::command::CommandRegistry;

type WinnerMap = HashMap<(KeyContext, KeySequence), usize>;

pub(super) fn build_index(
    revision: u64,
    declarations: &[&Declaration],
    group_labels: &[GroupLabel],
    leaders: &[KeyChord],
    commands: &CommandRegistry,
) -> EffectiveIndex {
    let winners = winner_map(declarations);
    let masks = build_masks(declarations, &winners);
    let active = active_declarations(declarations, &winners);
    let mut contexts = context_slots();
    for declaration in &active {
        let slot = context_slot(declaration.binding.mode);
        insert_declaration(&mut contexts[slot], &declaration.binding);
    }
    for context in [KeyContext::Normal, KeyContext::Insert, KeyContext::Visual] {
        let slot = context_slot(context);
        finalize_context(
            context,
            &mut contexts[slot],
            &active,
            group_labels,
            leaders,
            commands,
        );
    }
    EffectiveIndex::from_parts(revision, contexts, masks)
}

fn winner_map(declarations: &[&Declaration]) -> WinnerMap {
    let mut winners = HashMap::new();
    for (index, declaration) in declarations.iter().enumerate() {
        let key = (declaration.binding.mode, declaration.binding.keys.clone());
        winners.insert(key, index);
    }
    winners
}

fn build_masks(declarations: &[&Declaration], winners: &WinnerMap) -> Vec<MaskedEntry> {
    let mut masks = Vec::new();
    for (index, declaration) in declarations.iter().enumerate() {
        let key = (declaration.binding.mode, declaration.binding.keys.clone());
        let winner = winners[&key];
        if winner == index {
            continue;
        }
        let shadowed_by = declarations[winner];
        masks.push(MaskedEntry {
            declaration: (*declaration).clone(),
            shadowed_by: shadowed_by.clone(),
            reason: mask_reason(&shadowed_by.owner, &declaration.owner),
        });
    }
    masks
}

fn mask_reason(winner: &BindingOwner, loser: &BindingOwner) -> MaskReason {
    if winner.layer() > loser.layer() {
        MaskReason::HigherLayer
    } else {
        MaskReason::LaterDeclaration
    }
}

fn active_declarations<'a>(
    declarations: &[&'a Declaration],
    winners: &WinnerMap,
) -> Vec<&'a Declaration> {
    declarations
        .iter()
        .enumerate()
        .filter_map(|(index, declaration)| {
            let key = (declaration.binding.mode, declaration.binding.keys.clone());
            (winners[&key] == index).then_some(*declaration)
        })
        .collect()
}

fn insert_declaration(index: &mut ContextIndex, binding: &Binding) {
    let chords = binding.keys.chords();
    let Some(&first) = chords.first() else {
        return;
    };
    if !index.root_children.contains(&first) {
        index.root_children.push(first);
    }
    for length in 1..=chords.len() {
        let node = index
            .nodes
            .entry(chords[..length].to_vec())
            .or_insert_with(empty_node);
        if length == chords.len() {
            node.binding = Some(binding.clone());
        } else {
            let child = chords[length];
            if !node.children.contains(&child) {
                node.children.push(child);
            }
        }
    }
}

fn empty_node() -> PrefixNode {
    PrefixNode {
        binding: None,
        label: String::new(),
        source: BindingSource::Default,
        policy: PendingPolicy::Immediate,
        children: Vec::new(),
    }
}

fn finalize_context(
    context: KeyContext,
    index: &mut ContextIndex,
    active: &[&Declaration],
    group_labels: &[GroupLabel],
    leaders: &[KeyChord],
    commands: &CommandRegistry,
) {
    for (keys, node) in &mut index.nodes {
        let group_label = group_labels
            .iter()
            .find(|label| label.mode == context && label.keys.chords() == keys.as_slice())
            .map(|label| label.label.as_str());
        node.label = label_for(context, keys, node, active, group_label, commands);
        node.source = source_for(context, keys, node, active, group_label);
        node.policy = policy_for(context, keys, node, leaders);
    }
}

fn label_for(
    context: KeyContext,
    keys: &[KeyChord],
    node: &PrefixNode,
    active: &[&Declaration],
    group_label: Option<&str>,
    commands: &CommandRegistry,
) -> String {
    if let Some(binding) = &node.binding {
        return binding_description(binding, commands);
    }
    if let Some(label) = group_label {
        return label.to_string();
    }
    shortest_extension(active, context, keys)
        .map(|binding| binding_description(binding, commands))
        .unwrap_or_else(|| KeySequence::from_chords(keys.to_vec()).to_string())
}

fn source_for(
    context: KeyContext,
    keys: &[KeyChord],
    node: &PrefixNode,
    active: &[&Declaration],
    group_label: Option<&str>,
) -> BindingSource {
    if let Some(binding) = &node.binding {
        return binding.source;
    }
    if group_label.is_some() {
        return BindingSource::Default;
    }
    shortest_extension(active, context, keys)
        .map(|binding| binding.source)
        .unwrap_or(BindingSource::Default)
}

fn shortest_extension<'a>(
    active: &[&'a Declaration],
    context: KeyContext,
    prefix: &[KeyChord],
) -> Option<&'a Binding> {
    let mut shortest = None;
    for declaration in active {
        let binding = &declaration.binding;
        if binding.mode != context
            || binding.keys.len() <= prefix.len()
            || !binding.keys.starts_with(prefix)
        {
            continue;
        }
        let is_shorter =
            shortest.is_none_or(|current: &Binding| binding.keys.len() < current.keys.len());
        if is_shorter {
            shortest = Some(binding);
        }
    }
    shortest
}

fn policy_for(
    context: KeyContext,
    keys: &[KeyChord],
    node: &PrefixNode,
    leaders: &[KeyChord],
) -> PendingPolicy {
    if node.binding.is_some() {
        return if node.children.is_empty() {
            PendingPolicy::Immediate
        } else {
            PendingPolicy::TimeoutExact
        };
    }
    if context != KeyContext::Insert && is_leader_rooted(keys, leaders) {
        PendingPolicy::Hold
    } else {
        PendingPolicy::TimeoutFallback
    }
}

fn is_leader_rooted(keys: &[KeyChord], leaders: &[KeyChord]) -> bool {
    keys.first().is_some_and(|first| leaders.contains(first))
}
