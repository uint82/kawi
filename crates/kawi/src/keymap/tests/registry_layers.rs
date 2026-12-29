use super::super::*;
use super::{binding, default_leader, parse_with_leaders, registry, sequence};

#[test]
fn plugin_shadows_builtin_with_higher_layer_mask() {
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
    let effective = keymap.effective();
    let exact = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("plugin binding");
    assert_eq!(exact.command, commands.find("file.save").unwrap());
    assert_eq!(effective.masked().len(), 1);
    let mask = &effective.masked()[0];
    assert_eq!(mask.reason, MaskReason::HigherLayer);
    assert_eq!(mask.declaration.owner, BindingOwner::Builtin);
    assert_eq!(
        mask.shadowed_by.owner,
        BindingOwner::Plugin("one".to_string())
    );
}

#[test]
fn user_shadows_plugin_and_builtin_declarations() {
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
    let effective = keymap.effective();
    let exact = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("user binding");
    assert_eq!(exact.command, commands.find("file.quit").unwrap());
    assert_eq!(effective.masked().len(), 2);
    assert!(effective
        .masked()
        .iter()
        .all(|mask| mask.reason == MaskReason::HigherLayer
            && mask.shadowed_by.owner == BindingOwner::User));
}

#[test]
fn later_plugin_shadows_earlier_plugin_after_update() {
    let commands = registry();
    let mut keymap = KeymapRegistry::new(&commands);
    let keys = sequence("gx");
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        Binding::new(
            commands.find("file.save").unwrap(),
            KeyContext::Normal,
            keys.clone(),
            BindingSource::Plugin,
        ),
    );
    keymap.bind(
        &commands,
        BindingOwner::Plugin("two".to_string()),
        Binding::new(
            commands.find("file.quit").unwrap(),
            KeyContext::Normal,
            keys.clone(),
            BindingSource::Plugin,
        ),
    );
    keymap.bind(
        &commands,
        BindingOwner::Plugin("one".to_string()),
        Binding::new(
            commands.find("picker.files").unwrap(),
            KeyContext::Normal,
            keys.clone(),
            BindingSource::Plugin,
        ),
    );
    let effective = keymap.effective();
    let exact = effective
        .exact(KeyContext::Normal, keys.chords())
        .expect("binding");
    assert_eq!(exact.command, commands.find("file.quit").unwrap());
    assert_eq!(effective.masked().len(), 1);
    assert_eq!(effective.masked()[0].reason, MaskReason::LaterDeclaration);
    assert_eq!(
        effective.masked()[0].shadowed_by.owner,
        BindingOwner::Plugin("two".to_string())
    );
}
