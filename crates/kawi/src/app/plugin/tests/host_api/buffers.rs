use std::fs;
use std::path::Path;

use kawi_plugin::Capability;
use serde_json::{json, Value};

use super::{app, PLUGIN};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::App;

fn gated_app(root: &Path) -> App {
    write_manifest(root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(root);
    app
}

fn assert_denied_buffer_read(app: &mut App, method: &str, params: Value) {
    let before = app.plugins.logs(PLUGIN);
    let redraw = app.handle_plugin_host_request(PLUGIN, Value::Null, method, params);
    assert!(!redraw);

    let capability = Capability::EditorBuffers.name();
    let mut expected = before;
    expected.extend([
        format!("denied {capability}"),
        format!("{capability} is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call"),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}

#[test]
fn denied_buffer_get_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("buffer-get-gate");
    let mut app = gated_app(&root);

    assert_denied_buffer_read(
        &mut app,
        "buffer.get",
        json!({ "buffer": 1, "include_text": true }),
    );
    assert_eq!(
        app.editor.buffer_snapshot(1).expect("buffer").to_string(),
        "alpha"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_buffer_get_lines_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("buffer-get-lines-gate");
    let mut app = gated_app(&root);

    assert_denied_buffer_read(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": 1, "start_line": 0, "line_count": 2 }),
    );
    assert_eq!(
        app.editor.buffer_snapshot(1).expect("buffer").to_string(),
        "alpha"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_buffer_list_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("buffer-list-gate");
    let mut app = gated_app(&root);
    let before = app.editor.buffer_infos().len();

    assert_denied_buffer_read(&mut app, "buffer.list", Value::Null);
    assert_eq!(app.editor.buffer_infos().len(), before);
    fs::remove_dir_all(root).unwrap();
}
