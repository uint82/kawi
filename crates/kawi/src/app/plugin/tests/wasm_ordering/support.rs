use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use kawi_buffer::Buffer;
use kawi_plugin::{Capability, EffectiveCapabilities, Scope};
use sha2::{Digest, Sha256};

use super::super::common::{load_plugins, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT};
use crate::app::App;
use crate::keymap::Flavor;

pub(super) const PLUGIN: &str = "ordering";
pub(super) const WRAP: &str = " u(";
pub(super) const SLOW_WRAP: &str = " u)";
pub(super) const DELAY: &str = " ud";
pub(super) const LONG: &str = " ul";
pub(super) const FAIL: &str = " uf";
pub(super) const NOTICE: &str = " un";
pub(super) const TIMER: &str = " ut";
pub(super) const CONFIRM: &str = " uc";
const PLUGIN_POLL_INTERVAL: Duration = Duration::from_millis(5);

pub(super) struct PluginOptions {
    pub(super) timeout_ms: u64,
}

impl Default for PluginOptions {
    fn default() -> Self {
        Self { timeout_ms: 5000 }
    }
}

pub(super) fn deny_editor_write(app: &mut App) {
    let granted = [Capability::EditorRead, Capability::UiMessage]
        .into_iter()
        .map(|capability| (capability, Scope::Unscoped))
        .collect::<BTreeMap<_, _>>();
    app.plugins.capabilities.replace(BTreeMap::from([(
        PLUGIN.to_string(),
        EffectiveCapabilities { granted },
    )]));
}

pub(super) fn key(character: char) -> KeyEvent {
    KeyEvent::new_with_kind(
        KeyCode::Char(character),
        KeyModifiers::NONE,
        KeyEventKind::Press,
    )
}

pub(super) fn press(app: &mut App, text: &str) {
    for character in text.chars() {
        app.handle_key(key(character)).expect("key");
    }
}

pub(super) fn run_macro(app: &mut App, register: char, keys: &str) {
    app.editor.store_macro_register(register, keys.to_string());
    press(app, &format!("@{register}"));
}

pub(super) fn push(app: &mut App, event: Event) {
    app.events.push_input(event);
}

pub(super) fn push_buffered_input(app: &mut App, click_column: u16) {
    push(app, Event::Key(key('l')));
    push(app, Event::Paste("X".to_string()));
    push(
        app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: click_column,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }),
    );
}

pub(super) fn save_plugin(root: &Path, fixture: &str, body: &str) {
    let component =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture)).expect("wasm fixture");
    let dir = root.join(PLUGIN);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), &component).unwrap();
    fs::write(
        dir.join("plugin.toml"),
        format!(
            r#"name = "{PLUGIN}"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "sha256:{:x}"
{body}"#,
            Sha256::digest(&component)
        ),
    )
    .unwrap();
}

pub(super) fn ordering_app(name: &str, text: &str, options: PluginOptions) -> (PathBuf, App) {
    let root = temp_dir(name);
    save_plugin(
        &root,
        "../kawi-plugin/tests/fixtures/wasm/ordering.wasm",
        &format!(
            r#"timeout_ms = {}

[capabilities]
"editor.read" = true
"editor.write" = true
"ui.message" = true
"ui.prompt" = true
"ui.overlay" = true
"editor.schedule" = true

[[commands]]
id = "wrap"
title = "Wrap word"
coalesce_queued = true
[commands.keybindings]
normal = ["<leader>u("]

[[commands]]
id = "slow-wrap"
title = "Slow wrap word"
[commands.keybindings]
normal = ["<leader>u)"]

[[commands]]
id = "delay"
title = "Delay"
[commands.keybindings]
normal = ["<leader>ud"]

[[commands]]
id = "long"
title = "Long delay"
[commands.keybindings]
normal = ["<leader>ul"]

[[commands]]
id = "fail"
title = "Fail"
[commands.keybindings]
normal = ["<leader>uf"]

[[commands]]
id = "notice"
title = "Notice"
[commands.keybindings]
normal = ["<leader>un"]

[[commands]]
id = "timer"
title = "Timer"
[commands.keybindings]
normal = ["<leader>ut"]

[[commands]]
id = "confirm"
title = "Confirm"
[commands.keybindings]
normal = ["<leader>uc"]

[[commands]]
id = "overlay"
title = "Overlay"
[commands.keybindings]
normal = ["<leader>uo"]
"#,
            options.timeout_ms
        ),
    );
    let mut app = App::new(Buffer::from_string(text), Flavor::Vim);
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.plugins.restart(Some(PLUGIN)).unwrap();
    wait_until_ready(&mut app, PLUGIN);
    (root, app)
}

pub(super) fn wait_for_synthetic_end(app: &mut App) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while app.synthetic.is_active() {
        assert!(Instant::now() < deadline, "synthetic input timed out");
        app.wait_for_redraw().unwrap();
    }
}

pub(super) fn wait_for_plugin_idle(app: &mut App) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while app.plugins.is_in_flight(PLUGIN) || app.plugins.queue_depth(PLUGIN) > 0 {
        assert!(
            Instant::now() < deadline,
            "plugin work timed out: {:?}",
            app.plugins.logs(PLUGIN)
        );
        app.poll_plugins();
        std::thread::sleep(PLUGIN_POLL_INTERVAL);
    }
}

pub(super) fn drive(app: &mut App) {
    wait_for_synthetic_end(app);
    wait_for_plugin_idle(app);
}

pub(super) fn finish(app: &mut App) {
    drive(app);
    assert!(!app.synthetic.is_active());
    assert!(!app.plugins.is_in_flight(PLUGIN));
}

pub(super) fn lines(app: &App) -> Vec<String> {
    app.editor.visible_lines(0, app.editor.line_count())
}
