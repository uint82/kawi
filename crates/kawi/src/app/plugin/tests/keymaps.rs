use std::fs;

use super::common::*;
use crate::keymap::config::KeymapLoad;
use crate::keymap::{Binding, BindingSource, KeyContext, KeySequence};

#[test]
fn plugin_extension_stays_active_under_user_prefix() {
    let root = temp_dir("reload_reveal_default");
    manifest(&root);
    let mut app = app();
    load_plugins(&mut app, &root);
    let user_command = app.commands.find("file.save").expect("builtin");
    let user_keys = KeySequence::parse("<leader>p", &app.leaders).unwrap();
    let mut load = KeymapLoad::default();
    load.bindings.push(Binding::new(
        user_command,
        KeyContext::Normal,
        user_keys,
        BindingSource::User,
    ));
    app.apply_keymaps(load);
    let plugin_keys = KeySequence::parse("<leader>pp", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(KeyContext::Normal, plugin_keys.chords())
            .map(|binding| binding.source),
        Some(BindingSource::Plugin)
    );
    app.apply_keymaps(KeymapLoad::default());
    assert_eq!(
        app.keymaps
            .binding_at(KeyContext::Normal, plugin_keys.chords())
            .map(|binding| binding.source),
        Some(BindingSource::Plugin)
    );
    fs::remove_dir_all(root).unwrap();
}
