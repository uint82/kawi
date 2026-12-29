use crossterm::event::KeyCode;

use super::super::*;
use super::{binding, default_leader, parse_with_leaders, plain, registry, sequence};
use crate::keymap::defaults::LEADER_GROUPS;

#[test]
fn defaults_bind_all_builtin_leader_targets_and_visual_modes() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    let leader = default_leader();
    for group in LEADER_GROUPS {
        for command in group.commands {
            let expected = commands.find(command.command).expect("command");
            for key in std::iter::once(command.key).chain(command.aliases.iter().copied()) {
                let keys = parse_with_leaders(&format!("{}{key}", group.key), &[leader]);
                let normal = keymap
                    .effective()
                    .exact(KeyContext::Normal, keys.chords())
                    .expect("normal binding");
                assert_eq!(normal.command, expected);
                let visual = keymap.effective().exact(KeyContext::Visual, keys.chords());
                assert_eq!(visual.is_some(), group.visual);
            }
        }
    }
}

#[test]
fn defaults_preserve_leader_labels() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    for leader in default_leaders() {
        for group in LEADER_GROUPS {
            for command in group.commands {
                for key in std::iter::once(command.key).chain(command.aliases.iter().copied()) {
                    let keys = parse_with_leaders(&format!("{}{key}", group.key), &[leader]);
                    let exact = keymap
                        .effective()
                        .exact(KeyContext::Normal, keys.chords())
                        .expect("binding");
                    assert_eq!(exact.description.as_deref(), Some(command.label));
                }
            }
        }
    }
}

#[test]
fn set_leaders_rebuilds_builtin_bindings() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let old_keys = parse_with_leaders("ff", &[default_leader()]);
    let comma = plain(KeyCode::Char(','));
    keymap.set_leaders(&commands, vec![comma]);
    let new_keys = parse_with_leaders("ff", &[comma]);
    let new_exact = keymap
        .effective()
        .exact(KeyContext::Normal, new_keys.chords())
        .expect("new binding");
    assert_eq!(new_exact.command, commands.find("picker.files").unwrap());
    assert!(keymap
        .effective()
        .exact(KeyContext::Normal, old_keys.chords())
        .is_none());
}

#[test]
fn set_leaders_rebuilds_group_labels() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let comma = plain(KeyCode::Char(','));
    keymap.set_leaders(&commands, vec![comma]);
    let keys = [comma, plain(KeyCode::Char('f'))];
    let node = keymap
        .effective()
        .prefix(KeyContext::Normal, &keys)
        .expect("group prefix");
    assert_eq!(node.label, "find");
}

#[test]
fn set_leaders_preserves_plugin_and_user_bindings() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            "gx",
            BindingSource::Plugin,
        ),
    );
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.quit",
            KeyContext::Normal,
            "gy",
            BindingSource::User,
        ),
    );
    keymap.set_leaders(&commands, vec![plain(KeyCode::Char(','))]);
    let save = keymap
        .effective()
        .exact(KeyContext::Normal, sequence("gx").chords())
        .expect("plugin binding");
    let quit = keymap
        .effective()
        .exact(KeyContext::Normal, sequence("gy").chords())
        .expect("user binding");
    assert_eq!(save.command, commands.find("file.save").unwrap());
    assert_eq!(quit.command, commands.find("file.quit").unwrap());
}
