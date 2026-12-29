use super::binding::{Binding, BindingSource, KeyContext};
use super::chord::{KeyChord, KeySequence};
use super::config::expand_sequences;
use super::declaration::{BindingOwner, Declaration, GroupLabel};
use crate::command::{CommandId, CommandRegistry};

mod groups;

pub(crate) use groups::{LeaderCommand, LeaderGroup, LEADER_GROUPS};

pub(crate) struct DefaultLayer {
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) group_labels: Vec<GroupLabel>,
}

pub(crate) fn build(commands: &CommandRegistry, leaders: &[KeyChord]) -> DefaultLayer {
    let mut layer = DefaultLayer {
        declarations: Vec::new(),
        group_labels: Vec::new(),
    };
    for group in LEADER_GROUPS {
        add_group_labels(&mut layer.group_labels, group, leaders);
        for command in group.commands {
            add_command_bindings(&mut layer.declarations, commands, group, command, leaders);
        }
    }
    layer
}

fn add_group_labels(labels: &mut Vec<GroupLabel>, group: &LeaderGroup, leaders: &[KeyChord]) {
    let group_key = group.key.to_string();
    for keys in leader_sequences(&group_key, leaders) {
        push_group_label(labels, KeyContext::Normal, &keys, group.label);
        if group.visual {
            push_group_label(labels, KeyContext::Visual, &keys, group.label);
        }
    }
}

fn push_group_label(
    labels: &mut Vec<GroupLabel>,
    mode: KeyContext,
    keys: &KeySequence,
    label: &str,
) {
    if labels
        .iter()
        .any(|item| item.mode == mode && item.keys == *keys)
    {
        return;
    }
    labels.push(GroupLabel {
        mode,
        keys: keys.clone(),
        label: label.to_string(),
    });
}

fn add_command_bindings(
    declarations: &mut Vec<Declaration>,
    commands: &CommandRegistry,
    group: &LeaderGroup,
    command: &LeaderCommand,
    leaders: &[KeyChord],
) {
    let target = commands
        .find(command.command)
        .expect("built-in leader target is registered");
    let keys = std::iter::once(command.key).chain(command.aliases.iter().copied());
    for key in keys {
        let tail = format!("{}{}", group.key, key);
        for keys in leader_sequences(&tail, leaders) {
            push_binding(
                declarations,
                target,
                KeyContext::Normal,
                &keys,
                command.label,
            );
            if group.visual {
                push_binding(
                    declarations,
                    target,
                    KeyContext::Visual,
                    &keys,
                    command.label,
                );
            }
        }
    }
}

fn push_binding(
    declarations: &mut Vec<Declaration>,
    target: CommandId,
    mode: KeyContext,
    keys: &KeySequence,
    label: &str,
) {
    let declaration = Declaration::new(
        BindingOwner::Builtin,
        Binding::new(target, mode, keys.clone(), BindingSource::Default)
            .with_description(Some(label.to_string())),
    );
    if let Some(existing) = declarations
        .iter_mut()
        .find(|item| item.binding.mode == mode && item.binding.keys == declaration.binding.keys)
    {
        *existing = declaration;
    } else {
        declarations.push(declaration);
    }
}

fn leader_sequences(tail: &str, leaders: &[KeyChord]) -> Vec<KeySequence> {
    let text = format!("<leader>{tail}");
    expand_sequences(&text, leaders).expect("built-in leader sequence is valid")
}
