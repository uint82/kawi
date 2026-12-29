use crossterm::event::KeyCode;

use super::super::*;
use super::{binding, default_leader, parse_with_leaders, plain, registry, sequence, user_binding};

#[test]
fn candidates_group_aliases_for_same_target() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    let prefix = [default_leader(), plain(KeyCode::Char('f'))];
    let candidates = keymap.effective().candidates(KeyContext::Normal, &prefix);
    assert_eq!(candidates.len(), 5);
    let row = &candidates[0];
    assert_eq!(
        row.keys,
        vec![plain(KeyCode::Char('f')), plain(KeyCode::Char('p'))]
    );
    assert_eq!(
        row.binding.unwrap().command,
        commands.find("picker.files").unwrap()
    );
    assert_eq!(row.description, "project files");
}

#[test]
fn shadowed_alias_splits_candidate_row() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = parse_with_leaders("fp", &[default_leader()]);
    keymap.bind(
        &commands,
        BindingOwner::User,
        Binding::new(
            commands.find("file.save").unwrap(),
            KeyContext::Normal,
            keys,
            BindingSource::User,
        ),
    );
    let prefix = [default_leader(), plain(KeyCode::Char('f'))];
    let candidates = keymap.effective().candidates(KeyContext::Normal, &prefix);
    assert_eq!(candidates[0].keys, vec![plain(KeyCode::Char('f'))]);
    let find_row = candidates
        .iter()
        .find(|row| row.keys == [plain(KeyCode::Char('f'))])
        .expect("find key row");
    assert_eq!(find_row.description, "project files");
    let alias_row = candidates
        .iter()
        .find(|row| row.keys == [plain(KeyCode::Char('p'))])
        .expect("alias row");
    let description = &commands
        .spec(commands.find("file.save").unwrap())
        .unwrap()
        .description;
    assert_eq!(alias_row.description, description.as_str());
    assert_eq!(candidates.len(), 6);
}

#[test]
fn candidates_group_bindings_with_identical_args() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let target = commands.find("file.save").unwrap();
    for keys in ["zx", "zy"] {
        keymap.bind(
            &commands,
            BindingOwner::User,
            Binding::new(
                target,
                KeyContext::Normal,
                sequence(keys),
                BindingSource::User,
            )
            .with_args(Some(toml::Value::Integer(1))),
        );
    }
    let candidates = keymap
        .effective()
        .candidates(KeyContext::Normal, &[plain(KeyCode::Char('z'))]);
    assert_eq!(candidates.len(), 1);
    assert_eq!(
        candidates[0].keys,
        vec![plain(KeyCode::Char('x')), plain(KeyCode::Char('y'))]
    );
}

#[test]
fn candidates_split_bindings_with_different_args() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let target = commands.find("file.save").unwrap();
    for (keys, value) in [("zx", 1), ("zy", 2)] {
        keymap.bind(
            &commands,
            BindingOwner::User,
            Binding::new(
                target,
                KeyContext::Normal,
                sequence(keys),
                BindingSource::User,
            )
            .with_args(Some(toml::Value::Integer(value))),
        );
    }
    let candidates = keymap
        .effective()
        .candidates(KeyContext::Normal, &[plain(KeyCode::Char('z'))]);
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().all(|row| row.keys.len() == 1));
}

#[test]
fn prefix_only_candidate_has_no_binding() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    keymap.bind(
        &commands,
        BindingOwner::User,
        user_binding(&commands, "file.save", "zxy", "go"),
    );
    let candidates = keymap
        .effective()
        .candidates(KeyContext::Normal, &[plain(KeyCode::Char('z'))]);
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].binding.is_none());
    assert_eq!(candidates[0].keys, vec![plain(KeyCode::Char('x'))]);
    assert_eq!(candidates[0].description, "go");
}

#[test]
fn prefix_label_uses_shortest_extension() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    for (name, keys, description) in [("file.save", "zabc", "long"), ("file.quit", "zy", "short")] {
        keymap.bind(
            &commands,
            BindingOwner::User,
            user_binding(&commands, name, keys, description),
        );
    }
    let prefix = [plain(KeyCode::Char('z'))];
    let node = keymap
        .effective()
        .prefix(KeyContext::Normal, &prefix)
        .expect("prefix");
    assert_eq!(node.label, "short");
}

#[test]
fn group_label_used_for_prefix_without_exact_binding() {
    let commands = registry();
    let keymap = KeymapRegistry::new(&commands);
    let prefix = [default_leader(), plain(KeyCode::Char('f'))];
    let node = keymap
        .effective()
        .prefix(KeyContext::Normal, &prefix)
        .expect("group prefix");
    assert_eq!(node.label, "find");
}

#[test]
fn exact_binding_label_overrides_group_label() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = parse_with_leaders("f", &[default_leader()]);
    keymap.bind(
        &commands,
        BindingOwner::User,
        user_binding(&commands, "file.save", " f", "custom find"),
    );
    let effective = keymap.effective();
    let node = effective
        .prefix(KeyContext::Normal, keys.chords())
        .expect("exact group prefix");
    assert_eq!(node.label, "custom find");
    assert_eq!(node.policy, PendingPolicy::TimeoutExact);
}

#[test]
fn exact_prefix_label_falls_back_to_command_description() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = sequence("gx");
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
    let node = keymap
        .effective()
        .prefix(KeyContext::Normal, keys.chords())
        .expect("leaf");
    let description = &commands
        .spec(commands.find("file.save").unwrap())
        .unwrap()
        .description;
    assert_eq!(node.label, description.as_str());
}
