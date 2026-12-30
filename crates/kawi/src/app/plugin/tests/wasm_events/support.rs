use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kawi_buffer::Buffer;
use kawi_plugin::{InvocationContext, VariableScope, VariableTarget};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::super::common::{app, load_plugins, temp_dir, wait_until_ready};
use crate::app::App;
use crate::keymap::Flavor;

mod trigger;
use trigger::{revoke_event_capability, trigger, trigger_stage};

pub(super) const PLUGIN: &str = "wasm";
const TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const EVENTS: &[&str] = &[
    "buffer_opened",
    "file_opened",
    "buffer_closed",
    "buffer_changed",
    "file_saved",
    "buffer_enter",
    "buffer_leave",
    "cursor_moved",
    "selection_changed",
    "mode_changed",
    "diagnostics_changed",
    "window_created",
    "window_enter",
    "window_leave",
    "window_closed",
    "focus_gained",
    "focus_lost",
    "language_changed",
    "user",
];

pub(super) fn run_event(event: &str, denied: bool) -> String {
    let root = temp_dir(&format!("wasm-event-{event}"));
    let mut app = scenario_app(&root, event);
    load_plugin(&mut app, &root);
    register_and_record(&mut app, event);
    if denied {
        revoke_event_capability(&mut app, event);
    }
    trigger(&mut app, &root, event);
    let label = observe(&mut app, denied, event);
    drop(app);
    fs::remove_dir_all(root).unwrap();
    label
}

pub(super) fn run_recovery(event: &str) -> String {
    let root = temp_dir(&format!("wasm-event-recovery-{event}"));
    let mut app = scenario_app(&root, event);
    load_plugin(&mut app, &root);
    register_and_record(&mut app, event);
    let grants = app.plugins.capabilities.snapshot();
    revoke_event_capability(&mut app, event);
    trigger(&mut app, &root, event);
    assert_eq!(observe(&mut app, true, event), "");
    app.plugins.capabilities.replace(grants);
    trigger_stage(&mut app, &root, event, 1);
    let label = observe(&mut app, false, event);
    assert_eq!(plugin_variable(&app, "count"), Some(json!(1)));
    drop(app);
    fs::remove_dir_all(root).unwrap();
    label
}

fn scenario_app(root: &Path, event: &str) -> App {
    if event == "diagnostics_changed" {
        let path = root.join("main.txt");
        fs::write(&path, "alpha\n").unwrap();
        return App::new(
            Buffer::from_file(path.to_str().unwrap()).unwrap(),
            Flavor::Vim,
        );
    }
    app()
}

pub(super) fn load_plugin(app: &mut App, root: &Path) {
    write_plugin(root);
    let warnings = load_plugins(app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.plugins.restart(Some(PLUGIN)).unwrap();
    wait_until_ready(app, PLUGIN);
    app.poll_plugins();
    app.poll_plugins();
}

fn register_and_record(app: &mut App, event: &str) {
    invoke(app, "register-event", json!([event]));
    wait_until(app, |app| {
        !app.plugins.registered_autocmds(PLUGIN).is_empty()
    });
    invoke(app, "record", json!([]));
    wait_until(app, |app| {
        plugin_variable(app, "last") == Some(json!(""))
            && plugin_variable(app, "count") == Some(json!(0))
    });
}

pub(super) fn invoke(app: &mut App, command: &str, args: Value) {
    app.plugins
        .invoke_named(PLUGIN, command, args, InvocationContext::redacted())
        .unwrap();
}

fn observe(app: &mut App, denied: bool, event: &str) -> String {
    if denied {
        let deadline = Instant::now() + Duration::from_millis(300);
        while Instant::now() < deadline {
            app.poll_plugins();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(plugin_variable(app, "last"), Some(json!("")));
        assert_eq!(plugin_variable(app, "count"), Some(json!(0)));
        return String::new();
    }
    let deadline = Instant::now() + TIMEOUT;
    loop {
        app.poll_plugins();
        if let Some(Value::String(last)) = plugin_variable(app, "last") {
            if !last.is_empty() {
                return last;
            }
        }
        assert!(
            Instant::now() < deadline,
            "callback timed out for {event}: last={:?} count={:?} status={:?} logs={:?}",
            plugin_variable(app, "last"),
            plugin_variable(app, "count"),
            app.plugins.status(PLUGIN),
            app.plugins.logs(PLUGIN)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn wait_until(app: &mut App, mut ready: impl FnMut(&App) -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !ready(app) {
        app.poll_plugins();
        assert!(
            Instant::now() < deadline,
            "timed out: status={:?} logs={:?}",
            app.plugins.status(PLUGIN),
            app.plugins.logs(PLUGIN)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn plugin_variable(app: &App, key: &str) -> Option<Value> {
    app.plugins.get_variable(
        PLUGIN,
        VariableTarget {
            scope: VariableScope::Plugin,
            buffer: None,
            window: None,
        },
        key,
    )
}

fn write_plugin(root: &Path) {
    let bytes = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kawi-plugin/tests/fixtures/wasm/autocmds.wasm"),
    )
    .unwrap();
    let dir = root.join(PLUGIN);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), &bytes).unwrap();
    fs::write(
        dir.join("plugin.toml"),
        format!(
            r#"name = "{PLUGIN}"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "sha256:{:x}"

[capabilities]
"editor.read" = true
"editor.buffers" = true
"editor.control" = true
"editor.windows" = true
"editor.autocmds" = true
"editor.variables" = true
"diagnostics.read" = true
"ui.message" = true
"#,
            Sha256::digest(&bytes)
        ),
    )
    .unwrap();
}
