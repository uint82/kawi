use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::super::{app, items, key};
use super::support::{bind_plugin, breadcrumb, hint, plugin_command, BindingSpec};
use crate::keymap::{KeyContext, KeySequence};

#[test]
fn keyguide_merges_plugin_mapping_with_builtin_prefix() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.link", "Open Link");
    bind_plugin(
        &mut app,
        BindingSpec::normal("gz", Some("Open Link")),
        command,
    );
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "g");
    assert_eq!(hint(&app), None);
    let rows = items(&app);
    assert!(rows.contains(&"d  go to definition".to_string()));
    assert!(rows.contains(&"z  Open Link".to_string()));
}

#[test]
fn plugin_binding_replaces_builtin_keyguide_key() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.definition", "Plugin Definition");
    bind_plugin(
        &mut app,
        BindingSpec::normal("gd", Some("Plugin Definition")),
        command,
    );
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    let rows = items(&app);
    assert!(!rows.contains(&"d  go to definition".to_string()));
    assert_eq!(
        rows.iter()
            .filter(|item| item.starts_with("d  "))
            .cloned()
            .collect::<Vec<_>>(),
        ["d  Plugin Definition"]
    );
}

#[test]
fn plugin_only_prefix_shows_keyguide() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.help", "Quick Help");
    bind_plugin(
        &mut app,
        BindingSpec::normal("hz", Some("Quick Help")),
        command,
    );
    app.handle_key(key(KeyCode::Char('h'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "h");
    assert_eq!(hint(&app), None);
    assert_eq!(items(&app), ["z  Quick Help"]);
}

#[test]
fn keyguide_renders_special_chord_label() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.special", "Special");
    bind_plugin(
        &mut app,
        BindingSpec::normal("g<C-x>", Some("Special")),
        command,
    );
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    assert!(items(&app).contains(&"<C-x>  Special".to_string()));
}

#[test]
fn insert_plugin_prefix_shows_keyguide() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.insert", "Insert A");
    bind_plugin(
        &mut app,
        BindingSpec::insert("<C-x>a", Some("Insert A")),
        command,
    );
    app.handle_key(key(KeyCode::Char('i'))).expect("insert");
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL))
        .expect("prefix");
    assert_eq!(breadcrumb(&app), "<C-x>");
    assert_eq!(hint(&app), None);
    assert_eq!(items(&app), ["a  Insert A"]);
}

#[test]
fn keyguide_clears_when_plugin_prefix_is_unbound() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.link", "Open Link");
    bind_plugin(
        &mut app,
        BindingSpec::normal("gz", Some("Open Link")),
        command,
    );
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    assert!(items(&app).contains(&"z  Open Link".to_string()));
    let keys = KeySequence::parse("gz", &app.leaders).unwrap();
    app.keymaps.unbind(
        &app.commands,
        &crate::keymap::BindingOwner::Plugin("test".to_string()),
        KeyContext::Normal,
        &keys,
    );
    app.sync_keyguide();
    assert!(app.overlay_data().is_none());
}

#[test]
fn keyguide_cache_tracks_plugin_binding_changes() {
    let mut app = app();
    let first = plugin_command(&mut app, "test.link", "First");
    bind_plugin(&mut app, BindingSpec::normal("gz", Some("First")), first);
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    assert!(items(&app).contains(&"z  First".to_string()));
    let keys = KeySequence::parse("gz", &app.leaders).unwrap();
    app.keymaps.unbind(
        &app.commands,
        &crate::keymap::BindingOwner::Plugin("test".to_string()),
        KeyContext::Normal,
        &keys,
    );
    let second = plugin_command(&mut app, "test.link-two", "Second");
    bind_plugin(&mut app, BindingSpec::normal("gz", Some("Second")), second);
    app.handle_key(key(KeyCode::Char('g'))).expect("prefix");
    let rows = items(&app);
    assert!(rows.contains(&"z  Second".to_string()));
    assert!(!rows.contains(&"z  First".to_string()));
}
