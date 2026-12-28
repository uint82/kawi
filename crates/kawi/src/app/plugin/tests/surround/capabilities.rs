use std::fs;
use std::time::{Duration, Instant};

use kawi_plugin::{Capability, PluginHostEvent, PluginStatus};

use super::super::common::{app, PLUGIN_INVOCATION_TIMEOUT};
use super::support::*;
use crate::app::App;
use crate::keymap::{Binding, BindingSource, KeyContext, KeySequence};

const DENIED_MESSAGE: &str = "Surround: required editor permission was denied";
const NO_PAIR: &str = "Surround: no matching delimiter pair";
const STARTUP_POLL: Duration = Duration::from_millis(5);

fn assert_editor_denial(name: &str, capability: Capability) {
    let root = temp_root(name);
    let mut app = loaded(&root);
    assert!(app.editor.set_cursor_position(0, 2));
    let before = snapshot(&app);
    revoke(&mut app, capability);

    let reported = command_failure(&mut app, &FAMILIES[0].add_command());

    assert!(reported.contains(DENIED_MESSAGE), "{reported}");
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_editor_read_leaves_the_snapshot_unchanged() {
    assert_editor_denial("surround-deny-read", Capability::EditorRead);
}

#[test]
fn denied_editor_write_leaves_the_snapshot_unchanged() {
    assert_editor_denial("surround-deny-write", Capability::EditorWrite);
}

#[test]
fn denied_editor_control_stops_before_apply_and_leaves_the_snapshot_unchanged() {
    assert_editor_denial("surround-deny-control", Capability::EditorControl);
}

#[test]
fn denied_ui_message_preserves_failure_reporting_and_state() {
    let root = temp_root("surround-deny-message");
    let mut app = loaded(&root);
    assert!(app.editor.set_cursor_position(0, 2));
    let before = snapshot(&app);
    revoke(&mut app, Capability::UiMessage);

    let reported = chord_failure(&mut app, delete_chord());

    assert!(reported.contains(NO_PAIR), "{reported}");
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}

fn is_host_request(event: &PluginHostEvent, expected: &str) -> bool {
    matches!(event, PluginHostEvent::HostRequest { method, .. } if method == expected)
}

fn is_terminal_status(status: &PluginStatus) -> bool {
    matches!(
        status,
        PluginStatus::Ready
            | PluginStatus::Backoff { .. }
            | PluginStatus::Error(_)
            | PluginStatus::Disabled
    )
}

fn is_terminal_event(event: &PluginHostEvent) -> bool {
    matches!(event, PluginHostEvent::StatusChanged { status, .. } if is_terminal_status(status))
}

fn drive_startup(app: &mut App, mut before_handle: impl FnMut(&mut App, &PluginHostEvent)) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    let mut finished = false;
    while !finished {
        assert!(
            Instant::now() < deadline,
            "startup timed out: {:?}",
            status(app)
        );
        for event in app.plugins.drain_events() {
            before_handle(app, &event);
            let terminal = is_terminal_event(&event);
            app.handle_plugin_event(event);
            finished |= terminal;
        }
        if !finished {
            std::thread::sleep(STARTUP_POLL);
        }
    }
}

#[test]
fn denied_command_registration_leaves_no_commands_or_keymaps() {
    let root = temp_root("surround-deny-register");
    install_plugin(&root);
    let mut app = app();
    load(&mut app, &root);
    let mut denied = false;
    drive_startup(&mut app, |app, event| {
        if !denied && is_host_request(event, "command.register") {
            revoke(app, Capability::EditorCommands);
            denied = true;
        }
    });

    assert!(denied);
    assert!(
        matches!(status(&app), Some(PluginStatus::Backoff { .. })),
        "{:?}",
        status(&app)
    );
    assert!(app.plugins.registered_commands(PLUGIN).is_empty());
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    for id in COMMAND_IDS {
        assert!(app.commands.find(&format!("surround.{id}")).is_none());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_keymap_registration_keeps_commands_usable_without_shortcuts() {
    let root = temp_root("surround-deny-keymaps");
    install_plugin(&root);
    let mut app = app();
    load(&mut app, &root);
    let mut denied = false;
    drive_startup(&mut app, |app, event| {
        if !denied && is_host_request(event, "keymap.set") {
            revoke(app, Capability::EditorKeymaps);
            denied = true;
        }
    });

    assert!(denied);
    assert_eq!(status(&app), Some(PluginStatus::Ready));
    assert_eq!(app.last_message(), Some(ALL_DENIED_WARNING));
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    assert!(binding(&app, "<leader>u(", KeyContext::Normal).is_none());
    super::assert_commands(&app);
    assert!(app.editor.set_cursor_position(0, 2));
    command(&mut app, &FAMILIES[0].add_command());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_startup_warning_fails_initialization_and_cleans_registrations() {
    let root = temp_root("surround-deny-warning");
    install_plugin(&root);
    let mut app = app();
    let user_command = app.commands.find("none").expect("builtin command");
    let user_keys = KeySequence::parse("<leader>u(", &app.leaders).unwrap();
    app.keymaps.bind(Binding::new(
        user_command,
        KeyContext::Normal,
        user_keys.clone(),
        BindingSource::User,
    ));
    load(&mut app, &root);
    let mut denied = false;
    drive_startup(&mut app, |app, event| {
        if !denied && is_host_request(event, "ui.message") {
            revoke(app, Capability::UiMessage);
            denied = true;
        }
    });

    assert!(denied);
    assert!(
        matches!(status(&app), Some(PluginStatus::Backoff { .. })),
        "{:?}",
        status(&app)
    );
    assert!(app.plugins.registered_commands(PLUGIN).is_empty());
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    for id in COMMAND_IDS {
        assert!(app.commands.find(&format!("surround.{id}")).is_none());
    }
    assert_eq!(app.last_message(), None);
    assert_eq!(
        binding(&app, "<leader>u(", KeyContext::Normal)
            .expect("user binding")
            .source,
        BindingSource::User
    );
    fs::remove_dir_all(root).unwrap();
}
