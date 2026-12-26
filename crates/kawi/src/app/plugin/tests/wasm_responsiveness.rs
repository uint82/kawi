use std::fs;
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sha2::{Digest, Sha256};

use super::common::{app, load_plugins, start_plugin_command, temp_dir, wait_until_ready};
use crate::app::App;

const PLUGIN: &str = "spin";
const TIMEOUT_MS: u64 = 5000;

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
timeout_ms = {TIMEOUT_MS}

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
fn editor_input_runs_while_a_plugin_invocation_blocks() {
    let root = temp_dir("wasm-responsiveness");
    let mut app = spinning_app(&root);
    start_plugin_command(&mut app, &format!("{PLUGIN}.spin"), None);
    assert!(app.plugins.in_flight.contains(PLUGIN));

    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE))
        .expect("editor key");
    assert_eq!(app.editor.text_lines(), vec!["lpha"]);
    assert!(app.plugins.in_flight.contains(PLUGIN));

    app.poll_plugins();
    assert!(app.plugins.in_flight.contains(PLUGIN));
    app.plugins.stop_plugin(PLUGIN);
    fs::remove_dir_all(root).unwrap();
}
