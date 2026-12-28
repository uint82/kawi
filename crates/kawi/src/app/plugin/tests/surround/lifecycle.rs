use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kawi_plugin::{LockedPlugin, PluginHostEvent, PluginLock, PluginStatus};
use sha2::{Digest, Sha256};

use super::super::common::{app, configure_plugin_manager, PLUGIN_INVOCATION_TIMEOUT};
use super::support::*;
use crate::app::plugin::PluginLoadContext;
use crate::app::App;
use crate::keymap::KeyContext;

const MANAGED_SOURCE: &str = "local/surround";
const MANAGED_COMMIT: &str = "0000000000000000000000000000000000000000";
const MANAGED_API: u64 = 1;
const STOPPED_POLL: Duration = Duration::from_millis(5);

#[test]
fn reloading_a_stopped_plugin_restores_commands_keymaps_and_chords() {
    let root = temp_root("surround-restart-restore");
    let mut app = loaded(&root);
    app.plugins.stop_plugin(PLUGIN);
    wait_until(&mut app, |app| app.commands.find("surround.add").is_none());

    app.handle_plugin_command("restart surround");
    finish_startup(&mut app);

    assert_eq!(status(&app), Some(PluginStatus::Ready));
    super::assert_commands(&app);
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 30);
    assert!(app.editor.set_cursor_position(0, 2));
    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_disable_removes_registrations_and_enable_restores_them() {
    let root = temp_root("surround-managed-disable");
    let mut app = managed_app(&root);
    super::assert_commands(&app);

    app.handle_plugin_command("disable surround");
    wait_for_stopped_event(&mut app);
    assert!(!app.plugins.contains(PLUGIN));
    assert!(app.plugins.registered_commands(PLUGIN).is_empty());
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    for id in COMMAND_IDS {
        assert!(app.commands.find(&format!("surround.{id}")).is_none());
    }
    assert!(binding(&app, "<leader>u(", KeyContext::Normal).is_none());
    assert!(!app.plugin_manager.lock().plugins[PLUGIN].enabled);

    app.handle_plugin_command("enable surround");
    finish_startup(&mut app);
    assert_eq!(status(&app), Some(PluginStatus::Ready));
    super::assert_commands(&app);
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 30);
    assert!(app.plugin_manager.lock().plugins[PLUGIN].enabled);
    assert!(app.editor.set_cursor_position(0, 2));
    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

fn managed_app(root: &Path) -> App {
    let lock = install_managed(root);
    let mut app = app();
    configure_plugin_manager(&mut app, root);
    load_with_lock(&mut app, root, &lock);
    finish_startup(&mut app);
    app
}

fn install_managed(root: &Path) -> PluginLock {
    let installed = root.join("installed");
    fs::create_dir_all(&installed).unwrap();
    install_plugin(&installed);
    let component = fs::read(installed.join(PLUGIN).join("surround.wasm")).unwrap();
    let mut lock = PluginLock::default();
    lock.plugins.insert(
        PLUGIN.to_string(),
        LockedPlugin {
            source: MANAGED_SOURCE.to_string(),
            reference: None,
            commit: MANAGED_COMMIT.to_string(),
            signer: None,
            sha256: format!("sha256:{:x}", Sha256::digest(&component)),
            api: MANAGED_API,
            enabled: true,
        },
    );
    lock.save(&root.join("plugins.lock")).unwrap();
    lock
}

fn load_with_lock(app: &mut App, root: &Path, lock: &PluginLock) {
    let warnings: Vec<String> = app
        .plugins
        .load(
            PluginLoadContext {
                installed: &root.join("installed"),
                dev: root,
                managed_data: &root.join("plugin-data"),
                dev_data: &root.join("plugin-data-dev"),
                lock,
                workspace: root,
                settings: &root.join("plugins.toml"),
                commands: &mut app.commands,
                keymaps: &mut app.keymaps,
                leaders: &app.leaders,
                wake: app.events.wake(),
            },
            true,
        )
        .into_iter()
        .filter(|warning| !warning.contains("development plugin loaded"))
        .collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    app.rebuild_plugin_styles();
}

fn wait_for_stopped_event(app: &mut App) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    let mut stopped = false;
    while !stopped {
        assert!(Instant::now() < deadline, "plugin stop timed out");
        for event in app.plugins.drain_events() {
            stopped |= matches!(
                &event,
                PluginHostEvent::StatusChanged {
                    plugin,
                    status: PluginStatus::Stopped,
                } if plugin == PLUGIN
            );
            app.handle_plugin_event(event);
        }
        if !stopped {
            std::thread::sleep(STOPPED_POLL);
        }
    }
    app.poll_plugins();
}
