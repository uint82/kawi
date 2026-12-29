use crossterm::event::KeyCode;

use super::super::{app, items, key};
use super::support::{bind_plugin, plugin_command, BindingSpec};

#[test]
fn leader_plugin_shadow_keeps_builtin_alias() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Find Files");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>ff", Some("Find Files")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('f'))).expect("group");
    assert_eq!(
        items(&app),
        [
            "f  Find Files",
            "p  project files",
            "k  open buffers",
            "r  search and replace",
            "s  live grep",
            "w  grep current word",
        ]
    );
}

#[test]
fn leader_plugin_can_replace_builtin_alias() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.fp", "Plugin FP");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>fp", Some("Plugin FP")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('f'))).expect("group");
    assert_eq!(
        items(&app),
        [
            "f  project files",
            "k  open buffers",
            "p  Plugin FP",
            "r  search and replace",
            "s  live grep",
            "w  grep current word",
        ]
    );
}

#[test]
fn leader_plugins_can_shadow_both_builtin_keys() {
    let mut app = app();
    let ff = plugin_command(&mut app, "test.ff", "Plugin FF");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>ff", Some("Plugin FF")),
        ff,
    );
    let fp = plugin_command(&mut app, "test.fp", "Plugin FP");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>fp", Some("Plugin FP")),
        fp,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('f'))).expect("group");
    let rows = items(&app);
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0], "f  Plugin FF");
    assert!(rows.contains(&"p  Plugin FP".to_string()));
    assert!(!rows.iter().any(|item| item.contains("project files")));
}

#[test]
fn removing_plugin_alias_override_restores_builtin_alias_row() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.fp", "Plugin FP");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>fp", Some("Plugin FP")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('f'))).expect("group");
    assert!(items(&app).contains(&"p  Plugin FP".to_string()));
    let keys = crate::keymap::KeySequence::parse("<leader>fp", &app.leaders).unwrap();
    app.keymaps.unbind(
        &app.commands,
        &crate::keymap::BindingOwner::Plugin("test".to_string()),
        crate::keymap::KeyContext::Normal,
        &keys,
    );
    app.sync_keyguide();
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('f'))).expect("group");
    assert!(items(&app).contains(&"f/p  project files".to_string()));
}
