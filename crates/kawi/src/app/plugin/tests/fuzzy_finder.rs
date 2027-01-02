use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::common::{app, load_plugins, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT};
use crate::app::App;
use crate::keymap::{Binding, BindingOwner, BindingSource, KeyContext, KeySequence};

mod capabilities;
mod filenames;
mod grep;
mod interactions;
mod replace;

const PLUGIN: &str = "fuzzy-finder";
const COMMAND: &str = "fuzzy-finder.find-files";
const LIVE_GREP_COMMAND: &str = "fuzzy-finder.live-grep";
const SOURCE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/plugins/fuzzy-finder"
);

#[test]
fn startup_registers_find_files_and_live_grep_commands_and_keymaps() {
    let root = temp_dir("fuzzy-finder-startup");
    let app = loaded(&root);

    for (name, keys) in [(COMMAND, "<leader>pf"), (LIVE_GREP_COMMAND, "<leader>pg")] {
        let command = app.commands.find(name).expect("plugin command");
        let keys = KeySequence::parse(keys, &app.leaders).unwrap();
        let binding = app
            .keymaps
            .binding_at(KeyContext::Normal, keys.chords())
            .expect("plugin keymap");
        assert_eq!(binding.command, command);
        assert_eq!(binding.source, BindingSource::Plugin);
    }
    assert_eq!(
        app.plugins
            .registered_commands(PLUGIN)
            .iter()
            .map(|registered| registered.name.as_str())
            .collect::<Vec<_>>(),
        vec![COMMAND, LIVE_GREP_COMMAND]
    );
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn leader_p_f_lists_workspace_files_and_escape_closes_without_editing() {
    let root = temp_dir("fuzzy-finder-invoke");
    fs::write(root.join("alpha.txt"), "first").unwrap();
    fs::write(root.join("beta.txt"), "second").unwrap();
    let mut app = loaded(&root);

    press(&mut app, ' ');
    press(&mut app, 'p');
    press(&mut app, 'f');
    wait_until(&mut app, |app| {
        app.plugin_overlays
            .view()
            .is_some_and(|view| view.status.ends_with("| complete") && view.lines.len() >= 2)
    });
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Find Files: ");
    assert!(view.focus);
    let lines: Vec<_> = view
        .lines
        .iter()
        .map(|line| line.spans[0].text.as_str())
        .collect();
    assert!(lines.contains(&"alpha.txt"), "{lines:?}");
    assert!(lines.contains(&"beta.txt"), "{lines:?}");

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .expect("escape");
    wait_until(&mut app, |app| {
        app.plugin_overlays.view().is_none() && !app.plugins.in_flight.contains(PLUGIN)
    });
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert_eq!(app.last_message(), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn user_prefix_mapping_keeps_find_files_command_and_coexists() {
    let root = temp_dir("fuzzy-finder-conflict");
    install_plugin(&root);
    let mut app = app();
    let user_command = app.commands.find("none").expect("builtin command");
    let user_keys = KeySequence::parse("<leader>p", &app.leaders).unwrap();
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
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    finish_startup(&mut app);

    assert_eq!(app.last_message(), None);
    assert!(app.commands.find(COMMAND).is_some());
    assert!(app.commands.find(LIVE_GREP_COMMAND).is_some());
    let plugin_keys = KeySequence::parse("<leader>pf", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(KeyContext::Normal, plugin_keys.chords())
            .expect("plugin binding")
            .source,
        BindingSource::Plugin
    );
    let user_binding = app
        .keymaps
        .binding_at(KeyContext::Normal, user_keys.chords())
        .expect("user binding");
    assert_eq!(user_binding.source, BindingSource::User);
    assert_eq!(user_binding.command, user_command);
    assert_eq!(app.plugins.registered_keymaps(PLUGIN).len(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_the_plugin_removes_its_command_and_keymap() {
    let root = temp_dir("fuzzy-finder-stop");
    let mut app = loaded(&root);
    app.plugins.stop_plugin(PLUGIN);

    wait_until(&mut app, |app| app.commands.find(COMMAND).is_none());

    assert!(app.commands.find(COMMAND).is_none());
    assert!(app.commands.find(LIVE_GREP_COMMAND).is_none());
    for keys in ["<leader>pf", "<leader>pg"] {
        let keys = KeySequence::parse(keys, &app.leaders).unwrap();
        assert!(app
            .keymaps
            .binding_at(KeyContext::Normal, keys.chords())
            .is_none());
    }
    assert!(app.plugins.registered_commands(PLUGIN).is_empty());
    assert!(app.plugins.registered_keymaps(PLUGIN).is_empty());
    fs::remove_dir_all(root).unwrap();
}

fn loaded(root: &Path) -> App {
    install_plugin(root);
    let mut app = app();
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    finish_startup(&mut app);
    app
}

fn install_plugin(root: &Path) {
    let directory = root.join(PLUGIN);
    fs::create_dir_all(&directory).unwrap();
    let source = Path::new(SOURCE_DIR);
    fs::copy(source.join("plugin.toml"), directory.join("plugin.toml")).unwrap();
    fs::copy(
        source.join("fuzzy-finder.wasm"),
        directory.join("fuzzy-finder.wasm"),
    )
    .unwrap();
}

fn finish_startup(app: &mut App) {
    wait_until_ready(app, PLUGIN);
    app.poll_plugins();
}

fn wait_until(app: &mut App, condition: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while !condition(app) {
        assert!(
            Instant::now() < deadline,
            "plugin condition timed out: {:?} {:?} {:?} {:?} {:?}",
            app.last_message(),
            app.plugins.status(PLUGIN),
            app.plugins.logs(PLUGIN),
            app.plugins.in_flight.contains(PLUGIN),
            app.plugin_overlays
                .view()
                .map(|view| (view.title, view.status, view.lines.len()))
        );
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn press(app: &mut App, key: char) {
    app.handle_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE))
        .expect("key");
}
