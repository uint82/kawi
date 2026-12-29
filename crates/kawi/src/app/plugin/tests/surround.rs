use std::fs;

use kawi_plugin::KeyMode;

use self::support::*;
use super::common::{app, invoke_plugin_args, temp_dir};
use crate::app::App;
use crate::keymap::{Binding, BindingOwner, BindingSource, KeyContext, KeySequence};

mod capabilities;
mod chords;
mod errors;
mod interruption;
mod lifecycle;
mod mappings;
mod normal;
mod support;
mod undo;
mod visual;

#[test]
fn startup_registers_every_command_and_default_keymap() {
    let root = temp_dir("surround-startup");
    let app = loaded(&root);
    assert_commands(&app);

    let registered = app.plugins.registered_keymaps(PLUGIN);
    assert_eq!(registered.len(), 30);
    let mut normal = 0;
    let mut visual = 0;
    for keymap in &registered {
        match keymap.mode {
            KeyMode::Normal => normal += 1,
            KeyMode::Visual => visual += 1,
            other => panic!("unexpected keymap mode: {other:?}"),
        }
        let command = app
            .commands
            .find(&keymap.command)
            .expect("registered keymap command");
        let keys = KeySequence::parse(&keymap.keys, &app.leaders).unwrap();
        let binding = app
            .keymaps
            .binding_at(key_context(keymap.mode), keys.chords())
            .expect("resolved plugin keymap");
        assert_eq!(binding.command, command);
        assert_eq!(binding.source, BindingSource::Plugin);
    }
    assert_eq!((normal, visual), (15, 15));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn prefix_mapping_keeps_every_plugin_keymap() {
    let root = temp_dir("surround-prefix-conflict");
    install_plugin(&root);
    let mut app = app();
    let user_command = app.commands.find("none").expect("builtin command");
    for mode in [KeyContext::Normal, KeyContext::Visual] {
        let keys = KeySequence::parse("<leader>u", &app.leaders).unwrap();
        app.keymaps.bind(
            &app.commands,
            crate::keymap::BindingOwner::User,
            Binding::new(user_command, mode, keys, BindingSource::User),
        );
    }
    load(&mut app, &root);
    finish_startup(&mut app);

    assert_eq!(app.last_message(), None);
    assert_commands(&app);
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 30);
    let change_keys = KeySequence::parse("<leader>U(", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(KeyContext::Normal, change_keys.chords())
            .expect("change keymap")
            .source,
        BindingSource::Plugin
    );
    let delete_keys = KeySequence::parse("<leader>ud", &app.leaders).unwrap();
    for mode in [KeyContext::Normal, KeyContext::Visual] {
        assert_eq!(
            app.keymaps
                .binding_at(mode, delete_keys.chords())
                .expect("delete keymap")
                .source,
            BindingSource::Plugin
        );
    }
    let user_keys = KeySequence::parse("<leader>u", &app.leaders).unwrap();
    for mode in [KeyContext::Normal, KeyContext::Visual] {
        let binding = app
            .keymaps
            .binding_at(mode, user_keys.chords())
            .expect("user binding");
        assert_eq!(binding.source, BindingSource::User);
        assert_eq!(binding.command, user_command);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn exact_user_mapping_shadows_only_its_plugin_keymap() {
    let root = temp_dir("surround-exact-conflict");
    install_plugin(&root);
    let mut app = app();
    let user_command = app.commands.find("none").expect("builtin command");
    let user_keys = KeySequence::parse("<leader>u(", &app.leaders).unwrap();
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        Binding::new(
            user_command,
            KeyContext::Normal,
            user_keys.clone(),
            BindingSource::User,
        ),
    );
    load(&mut app, &root);
    finish_startup(&mut app);

    assert_eq!(app.last_message(), None);
    assert_commands(&app);
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 30);
    let normal_binding = app
        .keymaps
        .binding_at(KeyContext::Normal, user_keys.chords())
        .expect("user binding");
    assert_eq!(normal_binding.source, BindingSource::User);
    assert_eq!(normal_binding.command, user_command);
    let visual_binding = app
        .keymaps
        .binding_at(KeyContext::Visual, user_keys.chords())
        .expect("visual binding");
    assert_eq!(visual_binding.source, BindingSource::Plugin);
    let later_keys = KeySequence::parse("<leader>u[", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(KeyContext::Normal, later_keys.chords())
            .expect("later keymap")
            .source,
        BindingSource::Plugin
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_the_plugin_removes_every_command_and_keymap() {
    let root = temp_dir("surround-stop");
    let mut app = loaded(&root);
    let registered_keymaps = app.plugins.registered_keymaps(PLUGIN);
    app.plugins.stop_plugin(PLUGIN);

    wait_until(&mut app, |app| app.commands.find("surround.add").is_none());

    for id in COMMAND_IDS {
        assert!(app.commands.find(&format!("surround.{id}")).is_none());
    }
    assert!(app.plugins.registered_commands(PLUGIN).is_empty());
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    for keymap in registered_keymaps {
        let keys = KeySequence::parse(&keymap.keys, &app.leaders).unwrap();
        assert!(app
            .keymaps
            .binding_at(key_context(keymap.mode), keys.chords())
            .is_none());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn command_line_rejections_return_static_errors_without_editing() {
    let root = temp_dir("surround-arguments");
    let mut app = loaded(&root);
    let before = snapshot(&app);

    let missing = invoke_plugin_args(&mut app, "surround.add", None).expect("missing delimiter");
    assert!(
        missing.contains("Surround: missing delimiter argument"),
        "{missing}"
    );
    let extra = invoke_plugin_args(
        &mut app,
        "surround.add-parens",
        Some(toml::Value::String("(".to_string())),
    )
    .expect("unexpected argument");
    assert!(extra.contains("Surround: unexpected argument"), "{extra}");
    let unsupported = invoke_plugin_args(
        &mut app,
        "surround.change",
        Some(toml::Value::String("::".to_string())),
    )
    .expect("unsupported delimiter");
    assert!(
        unsupported.contains("Surround: unsupported delimiter"),
        "{unsupported}"
    );
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}

fn assert_commands(app: &App) {
    let registered = app.plugins.registered_commands(PLUGIN);
    assert_eq!(registered.len(), COMMAND_IDS.len());
    let mut ids: Vec<_> = registered
        .iter()
        .map(|command| command.id.as_str())
        .collect();
    let mut expected = COMMAND_IDS.to_vec();
    ids.sort_unstable();
    expected.sort_unstable();
    assert_eq!(ids, expected);
    for command in registered {
        assert_eq!(command.name, format!("surround.{}", command.id));
        assert!(!command.title.is_empty());
        assert!(!command.description.is_empty());
        assert!(command.aliases.is_empty());
        assert!(app.commands.find(&command.name).is_some());
    }
}
