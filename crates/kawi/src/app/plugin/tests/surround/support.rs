use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use kawi_buffer::Buffer;
use kawi_plugin::{Capability, EffectiveCapabilities, KeyMode, PluginStatus, Scope};

use super::super::common::{load_plugins, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT};
use crate::app::App;
use crate::keymap::KeySequence;
use crate::keymap::{Flavor, KeyContext};

mod snapshot;
pub(super) use snapshot::{snapshot, Snapshot};

pub(super) const PLUGIN: &str = "surround";
pub(super) const SOURCE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/plugins/surround"
);
pub(super) const COMMAND_IDS: [&str; 17] = [
    "add",
    "change",
    "add-parens",
    "change-parens",
    "add-brackets",
    "change-brackets",
    "add-braces",
    "change-braces",
    "add-angles",
    "change-angles",
    "add-double-quotes",
    "change-double-quotes",
    "add-single-quotes",
    "change-single-quotes",
    "add-backticks",
    "change-backticks",
    "delete",
];
pub(super) const PREFIX_WARNING: &str = "Surround: failed to bind 16 keymaps; first: <leader>u(";
pub(super) const EXACT_WARNING: &str = "Surround: failed to bind 1 keymap; first: <leader>u(";
pub(super) const ALL_DENIED_WARNING: &str =
    "Surround: failed to bind 30 keymaps; first: <leader>u(";
pub(super) const MESSAGE_SENTINEL: &str = "surround sentinel";
const PLUGIN_POLL_INTERVAL: Duration = Duration::from_millis(5);
const DELETE_CHORD: &str = " ud";
const ADD_KEY: char = 'u';
const CHANGE_KEY: char = 'U';

pub(super) struct Family {
    suffix: &'static str,
    open: &'static str,
    close: &'static str,
}

impl Family {
    const fn new(suffix: &'static str, open: &'static str, close: &'static str) -> Self {
        Self {
            suffix,
            open,
            close,
        }
    }

    pub(super) fn add_chord(&self) -> String {
        self.chord(ADD_KEY)
    }

    pub(super) fn change_chord(&self) -> String {
        self.chord(CHANGE_KEY)
    }

    pub(super) fn add_command(&self) -> String {
        format!("surround.add-{}", self.suffix)
    }

    pub(super) fn token(&self) -> &'static str {
        self.open
    }

    pub(super) fn close(&self) -> &'static str {
        self.close
    }

    fn chord(&self, key: char) -> String {
        format!(" {key}{}", self.open)
    }
}

pub(super) const FAMILIES: [Family; 7] = [
    Family::new("parens", "(", ")"),
    Family::new("brackets", "[", "]"),
    Family::new("braces", "{", "}"),
    Family::new("angles", "<", ">"),
    Family::new("double-quotes", "\"", "\""),
    Family::new("single-quotes", "'", "'"),
    Family::new("backticks", "`", "`"),
];

pub(super) fn delete_chord() -> &'static str {
    DELETE_CHORD
}

pub(super) fn nest(families: &[Family], content: &str) -> String {
    let mut text = String::new();
    for family in families {
        text.push_str(family.open);
    }
    text.push_str(content);
    for family in families.iter().rev() {
        text.push_str(family.close);
    }
    text
}

pub(super) fn loaded(root: &Path) -> App {
    loaded_with_text(root, "alpha")
}

pub(super) fn loaded_with_text(root: &Path, text: &str) -> App {
    install_plugin(root);
    let mut app = App::new(Buffer::from_string(text), Flavor::Vim);
    load(&mut app, root);
    finish_startup(&mut app);
    app
}

pub(super) fn temp_root(name: &str) -> PathBuf {
    temp_dir(name)
}

pub(super) fn install_plugin(root: &Path) {
    let directory = root.join(PLUGIN);
    fs::create_dir_all(&directory).unwrap();
    let source = Path::new(SOURCE_DIR);
    fs::copy(source.join("plugin.toml"), directory.join("plugin.toml")).unwrap();
    fs::copy(
        source.join("surround.wasm"),
        directory.join("surround.wasm"),
    )
    .unwrap();
}

pub(super) fn load(app: &mut App, root: &Path) {
    let warnings = load_plugins(app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
}

pub(super) fn finish_startup(app: &mut App) {
    wait_until_ready(app, PLUGIN);
    app.poll_plugins();
}

pub(super) fn key(character: char) -> KeyEvent {
    KeyEvent::new_with_kind(
        KeyCode::Char(character),
        KeyModifiers::NONE,
        KeyEventKind::Press,
    )
}

pub(super) fn press(app: &mut App, text: &str) {
    app.show_message(MESSAGE_SENTINEL.to_string());
    for character in text.chars() {
        app.handle_key(key(character)).expect("key");
    }
}

pub(super) fn chord(app: &mut App, keys: &str) {
    app.show_message(MESSAGE_SENTINEL.to_string());
    for character in keys.chars() {
        app.handle_key(key(character)).expect("key");
    }
    wait_plugin_idle(app);
    assert_eq!(app.last_message(), Some(MESSAGE_SENTINEL));
}

pub(super) fn command(app: &mut App, text: &str) {
    app.show_message(MESSAGE_SENTINEL.to_string());
    app.execute_command_text(text).expect("command");
    wait_plugin_idle(app);
    assert_eq!(app.last_message(), Some(MESSAGE_SENTINEL));
}

pub(super) fn command_failure(app: &mut App, text: &str) -> String {
    app.show_message(MESSAGE_SENTINEL.to_string());
    app.execute_command_text(text).expect("command");
    wait_plugin_idle(app);
    app.last_message()
        .filter(|message| *message != MESSAGE_SENTINEL)
        .expect("failure message")
        .to_string()
}

pub(super) fn chord_failure(app: &mut App, keys: &str) -> String {
    app.show_message(MESSAGE_SENTINEL.to_string());
    for character in keys.chars() {
        app.handle_key(key(character)).expect("key");
    }
    wait_plugin_idle(app);
    app.last_message()
        .filter(|message| *message != MESSAGE_SENTINEL)
        .expect("failure message")
        .to_string()
}

pub(super) fn assert_rejected(app: &mut App, before: &Snapshot, text: &str, message: &str) {
    let reported = command_failure(app, text);
    assert!(reported.contains(message), "{reported}");
    assert_eq!(&snapshot(app), before);
}

pub(super) fn wait_plugin_idle(app: &mut App) {
    wait_until(app, |app| {
        !app.plugins.is_in_flight(PLUGIN) && app.plugins.queue_depth(PLUGIN) == 0
    });
}

pub(super) fn wait_until(app: &mut App, condition: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while !condition(app) {
        assert!(
            Instant::now() < deadline,
            "plugin condition timed out: {:?} {:?} {:?} {:?}",
            app.last_message(),
            app.plugins.status(PLUGIN),
            app.plugins.logs(PLUGIN),
            app.plugins.in_flight.contains(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(PLUGIN_POLL_INTERVAL);
    }
}

pub(super) fn key_context(mode: KeyMode) -> KeyContext {
    match mode {
        KeyMode::Normal => KeyContext::Normal,
        KeyMode::Visual => KeyContext::Visual,
        other => panic!("unexpected keymap mode: {other:?}"),
    }
}

pub(super) fn binding<'a>(
    app: &'a App,
    keys: &str,
    mode: KeyContext,
) -> Option<&'a crate::keymap::Binding> {
    let sequence = KeySequence::parse(keys, &app.leaders).unwrap();
    app.keymaps.binding_at(mode, sequence.chords())
}

pub(super) fn status(app: &App) -> Option<PluginStatus> {
    app.plugins.status(PLUGIN)
}

pub(super) fn revoke(app: &mut App, capability: Capability) {
    let granted = Capability::ALL
        .into_iter()
        .filter(|candidate| *candidate != capability)
        .map(|candidate| (candidate, Scope::Unscoped))
        .collect();
    app.plugins.capabilities.replace(BTreeMap::from([(
        PLUGIN.to_string(),
        EffectiveCapabilities { granted },
    )]));
}
