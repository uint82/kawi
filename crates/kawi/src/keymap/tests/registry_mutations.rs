use super::super::*;
use super::{binding, default_leader, parse_with_leaders, registry, sequence};

#[test]
fn same_owner_update_replaces_in_place_and_noop_keeps_revision() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = sequence("gx");
    let quit = Binding::new(
        commands.find("file.quit").unwrap(),
        KeyContext::Normal,
        keys.clone(),
        BindingSource::User,
    );
    keymap.bind(
        &commands,
        BindingOwner::User,
        Binding::new(
            commands.find("file.save").unwrap(),
            KeyContext::Normal,
            keys.clone(),
            BindingSource::User,
        ),
    );
    let first_revision = keymap.revision();
    keymap.bind(&commands, BindingOwner::User, quit.clone());
    assert_eq!(keymap.revision(), first_revision + 1);
    assert!(keymap.effective().masked().is_empty());
    assert_eq!(
        keymap
            .effective()
            .exact(KeyContext::Normal, keys.chords())
            .unwrap()
            .command,
        commands.find("file.quit").unwrap()
    );
    keymap.bind(&commands, BindingOwner::User, quit);
    assert_eq!(keymap.revision(), first_revision + 1);
    assert_eq!(keymap.effective().revision(), keymap.revision());
}

#[test]
fn removing_overrides_reveals_each_lower_layer_in_order() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = parse_with_leaders("ff", &[default_leader()]);
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            " ff",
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
            " ff",
            BindingSource::User,
        ),
    );
    keymap.unbind(&commands, &BindingOwner::User, KeyContext::Normal, &keys);
    let effective = keymap.effective();
    let plugin = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("plugin binding");
    assert_eq!(plugin.command, commands.find("file.save").unwrap());
    assert_eq!(effective.masked().len(), 1);
    keymap.remove_plugin(&commands, "one");
    let default = keymap
        .effective()
        .exact(KeyContext::Normal, keys.chords())
        .expect("default binding");
    assert_eq!(default.command, commands.find("picker.files").unwrap());
    assert!(keymap.effective().masked().is_empty());
}

#[test]
fn unbind_restores_shadowed_binding() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = parse_with_leaders("ff", &[default_leader()]);
    keymap.bind(
        &commands,
        BindingOwner::User,
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            " ff",
            BindingSource::User,
        ),
    );
    let revision = keymap.revision();
    keymap.unbind(&commands, &BindingOwner::User, KeyContext::Normal, &keys);
    let effective = keymap.effective();
    let exact = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("restored binding");
    assert_eq!(exact.command, commands.find("picker.files").unwrap());
    assert!(effective.masked().is_empty());
    assert_eq!(keymap.revision(), revision + 1);
}

#[test]
fn remove_plugin_restores_shadowed_binding() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = parse_with_leaders("ff", &[default_leader()]);
    keymap.register_plugin("one");
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        binding(
            &commands,
            "file.save",
            KeyContext::Normal,
            " ff",
            BindingSource::Plugin,
        ),
    );
    keymap.remove_plugin(&commands, "one");
    let effective = keymap.effective();
    let exact = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("restored binding");
    assert_eq!(exact.command, commands.find("picker.files").unwrap());
    assert!(effective.masked().is_empty());
}

#[test]
fn replace_bindings_replaces_only_owner_bindings() {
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
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        binding(
            &commands,
            "file.quit",
            KeyContext::Normal,
            "gy",
            BindingSource::Plugin,
        ),
    );
    keymap.replace_bindings(
        &commands,
        BindingOwner::User,
        vec![binding(
            &commands,
            "picker.files",
            KeyContext::Normal,
            "gz",
            BindingSource::User,
        )],
    );
    let effective = keymap.effective();
    assert!(effective
        .exact(KeyContext::Normal, sequence("gx").chords())
        .is_none());
    assert!(effective
        .exact(KeyContext::Normal, sequence("gy").chords())
        .is_some());
    assert!(effective
        .exact(KeyContext::Normal, sequence("gz").chords())
        .is_some());
    assert!(effective.masked().is_empty());
}

#[test]
fn unbind_missing_binding_does_not_bump_revision() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let revision = keymap.revision();
    keymap.unbind(
        &commands,
        &BindingOwner::User,
        KeyContext::Normal,
        &sequence("gx"),
    );
    keymap.remove_plugin(&commands, "missing");
    assert_eq!(keymap.revision(), revision);
}
