use std::time::Duration;

use crossterm::event::KeyCode;
use kawi_editor::Mode;

use super::super::{app, items, key};
use super::support::{bind_plugin, plugin_command, BindingSpec};

#[test]
fn plugin_leader_prefix_survives_mapping_timeout() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Find Files");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Find Files")),
        command,
    );
    app.keymaps.set_timeout(Duration::ZERO);
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(app.flush_mapping_timeout().unwrap(), None);
    assert!(items(&app).contains(&"p  Find Files".to_string()));
    app.handle_key(key(KeyCode::Char('p'))).expect("prefix");
    assert_eq!(app.flush_mapping_timeout().unwrap(), None);
    assert_eq!(items(&app), ["f  Find Files"]);
    app.handle_key(key(KeyCode::Char('f'))).expect("command");
    assert!(app.overlay_data().is_none());
}

#[test]
fn exact_leader_mapping_still_times_out_among_longer_bindings() {
    let mut app = app();
    let command = app.commands.find("mode.visual").expect("command");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>p", Some("Exact P")),
        command,
    );
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Find Files")),
        command,
    );
    app.keymaps.set_timeout(Duration::ZERO);
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    app.handle_key(key(KeyCode::Char('p'))).expect("prefix");
    assert_eq!(app.flush_mapping_timeout().unwrap(), Some(false));
    assert_eq!(app.editor_mode(), Mode::Visual);
    assert!(app.overlay_data().is_none());
}

#[test]
fn visual_plugin_leader_prefix_survives_mapping_timeout() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.add", "Surround Add");
    bind_plugin(
        &mut app,
        BindingSpec::visual("<leader>u(", Some("Surround Add Parentheses")),
        command,
    );
    app.keymaps.set_timeout(Duration::ZERO);
    app.handle_key(key(KeyCode::Char('v'))).expect("visual");
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(app.flush_mapping_timeout().unwrap(), None);
    assert!(items(&app).contains(&"u  Surround Add Parentheses".to_string()));
    app.handle_key(key(KeyCode::Char('u'))).expect("prefix");
    assert_eq!(app.flush_mapping_timeout().unwrap(), None);
    assert_eq!(items(&app), ["(  Surround Add Parentheses"]);
}

#[test]
fn secondary_leader_does_not_show_primary_leader_plugin_rows() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Find Files");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Find Files")),
        command,
    );
    app.handle_key(key(KeyCode::Char('\\'))).expect("leader");
    assert!(!items(&app).contains(&"p  Find Files".to_string()));
}
