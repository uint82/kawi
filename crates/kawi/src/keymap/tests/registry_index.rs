use crossterm::event::KeyCode;

use super::super::*;
use super::{binding, default_leader, parse_with_leaders, plain, registry, sequence};

#[test]
fn exact_prefix_with_longer_binding_waits_for_timeout() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            "g",
            BindingSource::User,
        ),
    );
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.quit",
            KeyContext::Normal,
            "gg",
            BindingSource::User,
        ),
    );
    let effective = keymap.effective();
    let keys = [plain(KeyCode::Char('g'))];
    let node = effective.prefix(KeyContext::Normal, &keys).expect("prefix");
    assert_eq!(node.policy, PendingPolicy::TimeoutExact);
    assert!(effective.has_longer(KeyContext::Normal, &keys));
}

#[test]
fn leaf_binding_is_immediate() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            "gx",
            BindingSource::User,
        ),
    );
    let effective = keymap.effective();
    let keys = sequence("gx");
    let node = effective
        .prefix(KeyContext::Normal, keys.chords())
        .expect("leaf");
    assert_eq!(node.policy, PendingPolicy::Immediate);
    assert!(!effective.has_longer(KeyContext::Normal, keys.chords()));
}

#[test]
fn non_leader_prefix_uses_timeout_fallback() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            "zx",
            BindingSource::User,
        ),
    );
    let keys = [plain(KeyCode::Char('z'))];
    let node = keymap
        .effective()
        .prefix(KeyContext::Normal, &keys)
        .expect("prefix");
    assert_eq!(node.policy, PendingPolicy::TimeoutFallback);
}

#[test]
fn leader_prefix_holds_indefinitely() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    let keys = [default_leader()];
    let effective = keymap.effective();
    let node = effective.prefix(KeyContext::Normal, &keys).expect("leader");
    assert_eq!(node.policy, PendingPolicy::Hold);
    let group = [default_leader(), plain(KeyCode::Char('f'))];
    let group_node = effective
        .prefix(KeyContext::Normal, &group)
        .expect("group prefix");
    assert_eq!(group_node.policy, PendingPolicy::Hold);
}

#[test]
fn insert_leader_prefix_uses_timeout_fallback() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let leader = default_leader();
    let keys = parse_with_leaders("ff", &[leader]);
    keymap.bind(
        &commands,
        BindingOwner::User,
        Binding::new(
            commands.find("file.save").unwrap(),
            KeyContext::Insert,
            keys,
            BindingSource::User,
        ),
    );
    let prefix = [leader];
    let node = keymap
        .effective()
        .prefix(KeyContext::Insert, &prefix)
        .expect("insert prefix");
    assert_eq!(node.policy, PendingPolicy::TimeoutFallback);
}

#[test]
fn prefix_overlap_across_layers_keeps_all_bindings() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let leader = default_leader();
    let group_keys = [leader, plain(KeyCode::Char('f'))];
    let leaf_keys = parse_with_leaders("ff", &[leader]);
    let root_keys = [leader];
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        Binding::new(
            commands.find("file.save").unwrap(),
            KeyContext::Normal,
            parse_with_leaders("f", &[leader]),
            BindingSource::Plugin,
        ),
    );
    keymap.bind(
        &commands,
        BindingOwner::User,
        Binding::new(
            commands.find("file.quit").unwrap(),
            KeyContext::Normal,
            parse_with_leaders("", &[leader]),
            BindingSource::User,
        ),
    );
    let effective = keymap.effective();
    assert!(effective.masked().is_empty());
    let root = effective
        .prefix(KeyContext::Normal, &root_keys)
        .expect("root node");
    assert_eq!(root.policy, PendingPolicy::TimeoutExact);
    let group = effective
        .prefix(KeyContext::Normal, &group_keys)
        .expect("group node");
    assert_eq!(group.policy, PendingPolicy::TimeoutExact);
    assert_eq!(
        effective
            .exact(KeyContext::Normal, leaf_keys.chords())
            .unwrap()
            .command,
        commands.find("picker.files").unwrap()
    );
    assert_eq!(
        effective
            .exact(KeyContext::Normal, group_keys.as_slice())
            .unwrap()
            .command,
        commands.find("file.save").unwrap()
    );
}

#[test]
fn has_prefix_reports_registered_roots() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    let effective = keymap.effective();
    assert!(effective.has_prefix(KeyContext::Normal, &[]));
    assert!(effective.has_prefix(KeyContext::Normal, &[default_leader()]));
    assert!(!effective.has_prefix(KeyContext::Normal, &[plain(KeyCode::Char('q'))]));
    assert!(!effective.has_prefix(KeyContext::Insert, &[]));
}
