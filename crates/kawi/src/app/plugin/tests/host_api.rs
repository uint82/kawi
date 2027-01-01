use std::collections::BTreeMap;
use std::fs;

use kawi_buffer::Buffer;
use kawi_plugin::{
    BufferInfo as PluginBufferInfo, BufferState, Capability, EffectiveCapabilities,
    HostEnvironment, LineRange, PluginHostEvent, PluginStatus, RpcError, Scope, BUFFER_MODIFIED,
    BUFFER_NOT_ACTIVE, BUFFER_NOT_FOUND, BUFFER_NOT_OWNED, CAPABILITY_DENIED,
    MAX_HOST_RESPONSE_BYTES, MAX_LINE_RANGE_LINES, MODE_NOT_SUPPORTED, OPTION_NOT_FOUND,
};
use serde_json::{json, Value};

use super::common::{app, temp_dir, write_manifest};
use crate::app::App;
use crate::keymap::Flavor;

mod autocmds;
mod automation;
mod buffers;
mod events;
mod options;
mod redraw;
mod timers;
mod ui;
mod ui_prompt;
mod variables;
mod windows;

const PLUGIN: &str = "test";

fn grant(app: &mut App, capability: Capability, scope: Scope) {
    grant_all(app, [(capability, scope)]);
}

fn grant_all(app: &mut App, capabilities: impl IntoIterator<Item = (Capability, Scope)>) {
    let granted = capabilities.into_iter().collect::<BTreeMap<_, _>>();
    app.plugins.capabilities.replace(BTreeMap::from([(
        PLUGIN.to_string(),
        EffectiveCapabilities { granted },
    )]));
}

fn request(app: &mut App, method: &str, params: Value) -> Result<Value, kawi_plugin::RpcError> {
    app.handle_plugin_request(PLUGIN, method, params)
}

#[test]
fn lists_buffers_and_reads_their_state() {
    let mut app = app();
    let value = request(&mut app, "buffer.list", Value::Null).expect("list");
    let infos: Vec<PluginBufferInfo> = serde_json::from_value(value).expect("buffer infos");
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].buffer, 1);
    assert!(infos[0].path.is_none());

    let value = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": 1, "include_text": true }),
    )
    .expect("get");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_eq!(state.text.as_deref(), Some("alpha"));
    assert!(!state.modified);

    let error =
        request(&mut app, "buffer.get", json!({ "buffer": 99 })).expect_err("unknown buffer");
    assert_eq!(error.code, BUFFER_NOT_FOUND);
}

#[test]
fn reports_resolved_paths_for_buffer_and_state_reads() {
    #[cfg(unix)]
    {
        let root = temp_dir("resolved-path-host-api");
        let target = root.join("target.txt");
        fs::write(&target, "alpha\n").unwrap();
        let link = root.join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let expected = fs::canonicalize(&target)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        app.editor.open_file_buffer(link.to_str().unwrap()).unwrap();
        let buffer = app.editor.buffer_number() as u64;

        let list: Vec<PluginBufferInfo> =
            serde_json::from_value(request(&mut app, "buffer.list", Value::Null).unwrap()).unwrap();
        let listed = list.iter().find(|info| info.buffer == buffer).unwrap();
        assert_eq!(listed.resolved_path.as_deref(), Some(expected.as_str()));

        let state: BufferState = serde_json::from_value(
            request(
                &mut app,
                "buffer.get",
                json!({ "buffer": buffer, "include_text": false }),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(state.resolved_path.as_deref(), Some(expected.as_str()));

        let state: kawi_plugin::GetStateResult = serde_json::from_value(
            request(
                &mut app,
                "editor.get_state",
                json!({ "include_text": false }),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(state.resolved_path.as_deref(), Some(expected.as_str()));
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn buffer_get_lines_reads_an_inactive_buffer() {
    let mut app = app();
    let number = app.editor.create_scratch_buffer("one\ntwo\nthree", false);
    let value = request(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": number, "start_line": 1, "line_count": 2 }),
    )
    .expect("lines");
    let range: LineRange = serde_json::from_value(value).expect("line range");
    assert_eq!(range.buffer, number as u64);
    assert_eq!(range.start_line, 1);
    assert_eq!(range.lines, vec!["two", "three"]);
}

#[test]
fn buffer_get_lines_returns_empty_past_the_end() {
    let mut app = app();
    let value = request(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": 1, "start_line": 3, "line_count": 2 }),
    )
    .expect("lines");
    let range: LineRange = serde_json::from_value(value).expect("line range");
    assert!(range.lines.is_empty());
}

#[test]
fn buffer_get_lines_reports_missing_buffers_before_count_checks() {
    let mut app = app();
    let error = request(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": 99, "start_line": 0, "line_count": MAX_LINE_RANGE_LINES + 1 }),
    )
    .unwrap_err();
    assert_eq!(error.code, BUFFER_NOT_FOUND);
}

#[test]
fn buffer_get_lines_rejects_counts_above_the_line_limit() {
    let mut app = app();
    let error = request(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": 1, "start_line": 0, "line_count": MAX_LINE_RANGE_LINES + 1 }),
    )
    .unwrap_err();
    assert_eq!(error.code, kawi_plugin::INVALID_PARAMS);
}

#[test]
fn buffer_get_lines_rejects_a_line_at_the_host_response_limit() {
    let text = "x".repeat(MAX_HOST_RESPONSE_BYTES);
    let mut app = App::new(Buffer::from_string(&text), Flavor::Vim);
    let error = request(
        &mut app,
        "buffer.get_lines",
        json!({ "buffer": 1, "start_line": 0, "line_count": 1 }),
    )
    .unwrap_err();
    assert_eq!(error, RpcError::response_too_large());
}

#[test]
fn buffer_get_rejects_text_at_the_host_response_limit() {
    let text = "x".repeat(MAX_HOST_RESPONSE_BYTES);
    let mut app = App::new(Buffer::from_string(&text), Flavor::Vim);
    let error = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": 1, "include_text": true }),
    )
    .unwrap_err();
    assert_eq!(error, RpcError::response_too_large());
}

#[test]
fn buffer_get_omits_oversized_text_when_not_requested() {
    let text = "x".repeat(MAX_HOST_RESPONSE_BYTES);
    let mut app = App::new(Buffer::from_string(&text), Flavor::Vim);
    let value = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": 1, "include_text": false }),
    )
    .unwrap();
    assert!(value["text"].is_null());
}

#[test]
fn buffer_get_reports_missing_buffers_before_text_size_checks() {
    let mut app = app();
    let error = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": 99, "include_text": true }),
    )
    .unwrap_err();
    assert_eq!(error.code, BUFFER_NOT_FOUND);
}

#[test]
fn controls_the_active_buffer_cursor_selection_and_mode() {
    let mut app = app();
    grant(&mut app, Capability::EditorControl, Scope::Unscoped);

    let value = request(
        &mut app,
        "editor.set_cursor",
        json!({ "buffer": 1, "cursor": { "line": 0, "byte_column": 2 } }),
    )
    .expect("set cursor");
    let state: kawi_plugin::GetStateResult = serde_json::from_value(value).expect("state");
    assert_eq!(state.cursor.byte_column, 2);

    let value = request(
        &mut app,
        "editor.set_selection",
        json!({
            "buffer": 1,
            "selection": {
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 3 }
            }
        }),
    )
    .expect("set selection");
    let state: kawi_plugin::GetStateResult = serde_json::from_value(value).expect("state");
    assert_eq!(state.mode, "visual");
    assert!(state.selection.is_some());

    let value = request(
        &mut app,
        "editor.set_selection",
        json!({ "buffer": 1, "selection": null }),
    )
    .expect("clear selection");
    let state: kawi_plugin::GetStateResult = serde_json::from_value(value).expect("state");
    assert_eq!(state.mode, "normal");
    assert!(state.selection.is_none());

    let error = request(
        &mut app,
        "editor.set_mode",
        json!({ "buffer": 1, "mode": "command" }),
    )
    .expect_err("input mode is not supported");
    assert_eq!(error.code, MODE_NOT_SUPPORTED);

    app.editor.open_empty_buffer();
    let error = request(
        &mut app,
        "editor.set_cursor",
        json!({ "buffer": 1, "cursor": { "line": 0, "byte_column": 0 } }),
    )
    .expect_err("inactive buffer");
    assert_eq!(error.code, BUFFER_NOT_ACTIVE);
}

#[test]
fn denied_editor_get_lines_through_the_host_gate_logs_only_the_denial() {
    let root = temp_dir("editor-get-lines-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "editor.get_lines",
        json!({ "start_line": 0, "line_count": 1 }),
    );

    assert!(!redraw);
    assert_eq!(
        app.plugins.logs(PLUGIN),
        vec![
            "denied editor.read".to_string(),
            "editor.read is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
        ]
    );
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_editor_set_cursor_through_the_host_gate_leaves_the_cursor_unchanged() {
    let root = temp_dir("editor-set-cursor-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "editor.set_cursor",
        json!({ "buffer": 1, "cursor": { "line": 0, "byte_column": 2 } }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.control"));
    assert_eq!(app.cursor_position(), (0, 0));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_editor_set_selection_through_the_host_gate_leaves_selection_unchanged() {
    let root = temp_dir("editor-set-selection-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "editor.set_selection",
        json!({
            "buffer": 1,
            "selection": {
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 3 }
            }
        }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.control"));
    assert!(app.editor_selection().is_none());
    assert_eq!(app.editor.mode(), kawi_editor::Mode::Normal);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_editor_set_mode_through_the_host_gate_leaves_the_mode_unchanged() {
    let root = temp_dir("editor-set-mode-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "editor.set_mode",
        json!({ "buffer": 1, "mode": "insert" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.control"));
    assert_eq!(app.editor.mode(), kawi_editor::Mode::Normal);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lists_and_reads_options_by_name_or_alias() {
    let mut app = app();
    grant(&mut app, Capability::OptionsRead, Scope::Unscoped);

    let value =
        request(&mut app, "options.list", json!({ "prefix": "number" })).expect("list options");
    let infos: Vec<kawi_plugin::OptionInfo> = serde_json::from_value(value).expect("options");
    let names = infos
        .iter()
        .map(|info| info.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["number", "numberwidth"]);

    let value = request(&mut app, "options.get", json!({ "name": "sw" })).expect("alias");
    let info: kawi_plugin::OptionInfo = serde_json::from_value(value).expect("option");
    assert_eq!(info.name, "shiftwidth");
    assert_eq!(info.kind, "integer");
    assert_eq!(info.scope, "buffer");
    assert_eq!(info.section, "editor");

    let error =
        request(&mut app, "options.get", json!({ "name": "nope" })).expect_err("unknown option");
    assert_eq!(error.code, OPTION_NOT_FOUND);
}

#[test]
fn denied_options_set_through_the_host_gate_leaves_the_option_unchanged() {
    let root = temp_dir("options-set-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "options.set",
        json!({ "name": "number", "value": false }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied options.write"));
    assert!(app.editor.number());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_options_reset_through_the_host_gate_leaves_the_option_unchanged() {
    let root = temp_dir("options-reset-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    app.editor.set_number(false);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "options.reset",
        json!({ "name": "number" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied options.write"));
    assert!(!app.editor.number());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn authorizes_buffer_writes_by_path_scope() {
    let root = temp_dir("host_api_paths").canonicalize().unwrap();
    let outside = root.parent().unwrap().join(format!(
        "{}_outside.txt",
        root.file_name().unwrap().to_string_lossy()
    ));
    fs::write(root.join("allowed.txt"), "hello").unwrap();
    fs::write(&outside, "outside").unwrap();
    write_manifest(&root, "test", "0.1.0", "");

    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    app.plugins.environment = Some(HostEnvironment::from_paths(Some(root.clone()), None));
    grant(
        &mut app,
        Capability::EditorBuffersWrite,
        Scope::Paths(vec!["$WORKSPACE".to_string()]),
    );

    let value = request(
        &mut app,
        "buffer.open",
        json!({ "path": "$WORKSPACE/allowed.txt" }),
    )
    .expect("allowed path");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_eq!(
        state.path.as_deref(),
        Some(root.join("allowed.txt").to_str().unwrap())
    );

    let revision = state.revision;
    let value = request(
        &mut app,
        "buffer.apply_edit",
        json!({
            "buffer": state.buffer,
            "revision": revision,
            "edits": [{
                "start": { "line": 0, "byte_column": 5 },
                "end": { "line": 0, "byte_column": 5 },
                "text": "!"
            }]
        }),
    )
    .expect("apply edit");
    let result: kawi_plugin::ApplyEditResult = serde_json::from_value(value).expect("result");
    assert!(result.revision > revision);
    assert_eq!(app.editor.document_snapshot().to_string(), "hello!");

    let relative = format!(
        "$WORKSPACE/../{}",
        outside.file_name().unwrap().to_string_lossy()
    );
    let error =
        request(&mut app, "buffer.open", json!({ "path": relative })).expect_err("outside scope");
    assert_eq!(error.code, CAPABILITY_DENIED);

    fs::remove_dir_all(root).unwrap();
    let _ = fs::remove_file(outside);
}

#[test]
fn authorizes_buffer_writes_in_plugin_data() {
    let root = temp_dir("host_api_data").canonicalize().unwrap();
    let data = root.join("plugin-data").join("test");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state.txt"), "state").unwrap();
    write_manifest(&root, "test", "0.1.0", "");

    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    app.plugins.catalog.plugins[0].data_dir = Some(data.clone());
    app.plugins.environment = Some(HostEnvironment::from_paths(Some(root.clone()), None));
    grant(
        &mut app,
        Capability::EditorBuffersWrite,
        Scope::Paths(vec!["$PLUGIN_DATA".to_string()]),
    );

    let value = request(
        &mut app,
        "buffer.open",
        json!({ "path": "$PLUGIN_DATA/state.txt" }),
    )
    .expect("plugin data path");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");

    assert_eq!(
        state.path.as_deref(),
        Some(data.join("state.txt").to_str().unwrap())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_buffer_open_through_the_host_gate_adds_no_buffer() {
    let root = temp_dir("buffer-open-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    let buffers = app.editor.all_buffer_numbers();

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "buffer.open",
        json!({ "path": "$WORKSPACE/denied.txt" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.buffers.write"));
    assert_eq!(app.editor.all_buffer_numbers(), buffers);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_buffer_create_through_the_host_gate_adds_no_buffer() {
    let root = temp_dir("buffer-create-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    let buffers = app.editor.all_buffer_numbers();

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "buffer.create",
        json!({ "text": "scratch\n" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.buffers.write"));
    assert_eq!(app.editor.all_buffer_numbers(), buffers);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn creates_and_closes_owned_scratch_buffers() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);

    let value = request(
        &mut app,
        "buffer.create",
        json!({ "text": "scratch text\n" }),
    )
    .expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_ne!(state.buffer, 1);
    assert_eq!(state.path, None);
    assert_eq!(state.text, None);
    assert!(!state.modified);
    assert_eq!(app.editor.buffer_number(), 1);

    let value = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": state.buffer, "include_text": true }),
    )
    .expect("get scratch");
    let text: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_eq!(text.text.as_deref(), Some("scratch text\n"));

    request(&mut app, "buffer.close", json!({ "buffer": state.buffer })).expect("close");
    let error = request(&mut app, "buffer.get", json!({ "buffer": state.buffer }))
        .expect_err("closed buffer");
    assert_eq!(error.code, BUFFER_NOT_FOUND);
}

#[test]
fn denied_buffer_close_through_the_host_gate_leaves_scratch_open() {
    let root = temp_dir("buffer-close-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(
        &mut app,
        "buffer.create",
        json!({ "text": "scratch text\n" }),
    )
    .expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    grant_all(&mut app, []);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "buffer.close",
        json!({ "buffer": state.buffer }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.buffers.write"));
    assert!(app.plugins.owns_buffer(PLUGIN, state.buffer));
    let value = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": state.buffer, "include_text": true }),
    )
    .expect("get scratch");
    let after: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_eq!(after.text.as_deref(), Some("scratch text\n"));
    assert_eq!(after.revision, state.revision);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn edits_an_owned_scratch_buffer_without_a_path_scope() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(
        &mut app,
        "buffer.create",
        json!({ "text": "scratch text\n" }),
    )
    .expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    app.editor.buffer_select(state.buffer as usize);

    let value = request(
        &mut app,
        "buffer.apply_edit",
        json!({
            "buffer": state.buffer,
            "revision": state.revision,
            "edits": [{
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 0 },
                "text": "edited "
            }]
        }),
    )
    .expect("edit scratch");
    let result: kawi_plugin::ApplyEditResult = serde_json::from_value(value).expect("result");
    assert!(result.revision > state.revision);
    assert_eq!(
        app.editor.document_snapshot().to_string(),
        "edited scratch text\n"
    );
}

#[test]
fn denied_buffer_apply_edit_through_the_host_gate_leaves_scratch_text_unchanged() {
    let root = temp_dir("buffer-edit-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(
        &mut app,
        "buffer.create",
        json!({ "text": "scratch text\n" }),
    )
    .expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    grant_all(&mut app, []);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "buffer.apply_edit",
        json!({
            "buffer": state.buffer,
            "revision": state.revision,
            "edits": [{
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 0 },
                "text": "edited "
            }]
        }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied editor.buffers.write"));
    let value = request(
        &mut app,
        "buffer.get",
        json!({ "buffer": state.buffer, "include_text": true }),
    )
    .expect("get scratch");
    let after: BufferState = serde_json::from_value(value).expect("buffer state");
    assert_eq!(after.text.as_deref(), Some("scratch text\n"));
    assert_eq!(after.revision, state.revision);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_edits_to_pathless_buffers_the_plugin_does_not_own() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let revision = app.editor.buffer_revision();

    let error = request(
        &mut app,
        "buffer.apply_edit",
        json!({
            "buffer": 1,
            "revision": revision,
            "edits": [{
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 0 },
                "text": "x"
            }]
        }),
    )
    .expect_err("user pathless buffer");
    assert_eq!(error.code, CAPABILITY_DENIED);
}

#[test]
fn closing_an_owned_buffer_replaces_it_in_every_window() {
    let mut app = app();
    grant_all(
        &mut app,
        [
            (Capability::EditorBuffersWrite, Scope::Unscoped),
            (Capability::EditorWindows, Scope::Unscoped),
        ],
    );
    let value = request(&mut app, "buffer.create", json!({ "text": "note\n" })).expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    request(
        &mut app,
        "window.open",
        json!({ "buffer": state.buffer, "direction": "vertical" }),
    )
    .expect("open window");
    assert_eq!(app.windows.count_buffer(state.buffer as usize), 1);

    request(&mut app, "buffer.close", json!({ "buffer": state.buffer })).expect("close");
    assert_eq!(app.windows.count_buffer(state.buffer as usize), 0);
    assert_eq!(app.windows.count_buffer(1), 2);
}

#[test]
fn buffer_lifecycle_requires_the_buffer_write_capability() {
    let mut app = app();
    for method in ["buffer.create", "buffer.close"] {
        assert_eq!(
            app.plugins.denied_capability(PLUGIN, method),
            Some(Capability::EditorBuffersWrite)
        );
    }
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    for method in ["buffer.create", "buffer.close"] {
        assert_eq!(app.plugins.denied_capability(PLUGIN, method), None);
    }
}

#[test]
fn rejects_closing_buffers_the_plugin_does_not_own() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);

    let error = request(&mut app, "buffer.close", json!({ "buffer": 1 })).expect_err("user buffer");
    assert_eq!(error.code, BUFFER_NOT_OWNED);
    assert!(app.editor.buffer_is_dirty(1).is_some());

    let error = request(&mut app, "buffer.close", json!({ "buffer": 99 })).expect_err("unknown");
    assert_eq!(error.code, BUFFER_NOT_OWNED);

    let value = request(
        &mut app,
        "buffer.create",
        json!({ "text": "other plugin text\n" }),
    )
    .expect("create");
    let other: BufferState = serde_json::from_value(value).expect("buffer state");
    app.plugins.claim_buffer("other", other.buffer);
    let error = request(&mut app, "buffer.close", json!({ "buffer": other.buffer }))
        .expect_err("other plugin buffer");
    assert_eq!(error.code, BUFFER_NOT_OWNED);
    assert!(app.editor.buffer_is_dirty(other.buffer as usize).is_some());
}

#[test]
fn closing_a_vanished_buffer_releases_ownership() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(&mut app, "buffer.create", json!({ "text": "gone\n" })).expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    app.editor
        .close_buffer(state.buffer as usize, true)
        .unwrap();

    let error = request(&mut app, "buffer.close", json!({ "buffer": state.buffer }))
        .expect_err("vanished buffer");
    assert_eq!(error.code, BUFFER_NOT_FOUND);
    assert!(!app.plugins.owns_buffer(PLUGIN, state.buffer));
}

#[test]
fn closing_a_modified_owned_buffer_requires_force() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(&mut app, "buffer.create", json!({ "text": "note\n" })).expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");
    app.editor.buffer_select(state.buffer as usize);
    app.editor.apply(kawi_editor::Action::EnterInsert);
    app.editor.apply(kawi_editor::Action::InsertChar('x'));
    app.editor.apply(kawi_editor::Action::ExitInsert);

    let error = request(&mut app, "buffer.close", json!({ "buffer": state.buffer }))
        .expect_err("modified buffer");
    assert_eq!(error.code, BUFFER_MODIFIED);
    assert!(app.editor.buffer_is_dirty(state.buffer as usize).is_some());
    assert!(app.plugins.owns_buffer(PLUGIN, state.buffer));

    request(
        &mut app,
        "buffer.close",
        json!({ "buffer": state.buffer, "force": true }),
    )
    .expect("forced close");
    assert!(app.editor.buffer_is_dirty(state.buffer as usize).is_none());
}

#[test]
fn stopping_a_plugin_closes_the_buffers_it_created() {
    let mut app = app();
    grant(&mut app, Capability::EditorBuffersWrite, Scope::Unscoped);
    let value = request(&mut app, "buffer.create", json!({ "text": "temp\n" })).expect("create");
    let state: BufferState = serde_json::from_value(value).expect("buffer state");

    app.handle_plugin_event(PluginHostEvent::StatusChanged {
        plugin: PLUGIN.to_string(),
        status: PluginStatus::Stopped,
    });
    assert!(app.editor.buffer_is_dirty(state.buffer as usize).is_none());
}
