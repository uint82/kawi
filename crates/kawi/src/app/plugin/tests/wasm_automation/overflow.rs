use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kawi_plugin::{InvocationContext, TimerAfterParams, MAX_PLUGIN_TIMERS};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::app::plugin::tests::common::{app, load_plugins, temp_dir, wait_until_ready};
use crate::app::App;

const PLUGIN: &str = "spin";
const SPIN_DELAY: Duration = Duration::from_millis(50);

fn write_plugin(root: &Path) {
    let bytes = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../kawi-plugin/tests/fixtures/wasm/loop.wasm"),
    )
    .expect("loop fixture");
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
timeout_ms = 5000
subscribes = ["file_saved"]

[capabilities]
"editor.read" = true
"editor.schedule" = true

[[commands]]
id = "spin"
title = "Spin"
"#,
            Sha256::digest(&bytes)
        ),
    )
    .unwrap();
}

fn spinning_app(root: &Path) -> App {
    write_plugin(root);
    let mut app = app();
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.plugins.restart(Some(PLUGIN)).unwrap();
    wait_until_ready(&mut app, PLUGIN);
    app
}

#[test]
fn timer_callback_queue_overflow_drops_the_last_callback_with_a_log() {
    let root = temp_dir("timer-callback-overflow");
    let mut app = spinning_app(&root);
    app.plugins
        .invoke_named(PLUGIN, "spin", Value::Null, InvocationContext::redacted())
        .expect("spin invocation");
    std::thread::sleep(SPIN_DELAY);
    app.plugins.file_saved(1, None, 1);

    let now = Instant::now();
    for _ in 0..MAX_PLUGIN_TIMERS {
        app.plugins
            .register_after_timer(
                PLUGIN,
                TimerAfterParams {
                    delay_ms: 0,
                    payload: None,
                },
                now,
            )
            .expect("timer");
    }
    app.plugins
        .dispatch_due_timers(now + Duration::from_millis(1));

    let dropped = app
        .plugins
        .logs(PLUGIN)
        .into_iter()
        .filter(|line| line == "event queue full; dropping timer callback")
        .count();
    assert_eq!(dropped, 1);
    app.plugins.stop_plugin(PLUGIN);
    fs::remove_dir_all(root).unwrap();
}
