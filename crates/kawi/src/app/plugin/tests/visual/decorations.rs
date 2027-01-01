use std::fs;

use kawi_plugin::{
    Decoration, DecorationScope, DecorationStyle, INVALID_PARAMS, MAX_PLUGIN_DECORATIONS,
    STALE_REVISION,
};
use kawi_tui::frame::{DecorationSpan, Sign, VirtualTextKind};
use serde_json::{json, Value};

use super::{decorations_params, highlight, set_decorations, set_decorations_scoped, sign};
use crate::app::plugin::tests::common::{app, temp_dir, write_manifest};

const PLUGIN: &str = "visual";

#[derive(Debug, PartialEq, Eq)]
struct DecorationState {
    spans: Vec<DecorationSpan>,
    virtual_texts: Vec<Vec<(String, VirtualTextKind)>>,
    signs: Vec<Option<Sign>>,
}

fn decoration_state(app: &crate::app::App, buffer: usize) -> DecorationState {
    let rows = [0];
    let virtual_texts = app
        .plugin_decorations
        .virtual_texts(buffer, &rows)
        .into_iter()
        .map(|row| row.into_iter().map(|text| (text.text, text.kind)).collect())
        .collect();
    DecorationState {
        spans: app.plugin_decorations.spans(buffer, &rows),
        virtual_texts,
        signs: app.plugin_decorations.signs(buffer, &rows),
    }
}

fn virtual_text() -> Decoration {
    Decoration::VirtualText {
        line: 0,
        text: "note".to_string(),
        group: None,
        style: Some(DecorationStyle::Muted),
    }
}

fn all_decoration_kinds() -> Vec<Decoration> {
    vec![highlight(), virtual_text(), sign()]
}

#[test]
fn denied_editor_set_decorations_through_the_host_gate_leaves_decorations_unchanged() {
    let root = temp_dir("editor-decorations-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let mut app = app();
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    set_decorations(&mut app, all_decoration_kinds()).unwrap();
    let buffer = app.editor.buffer_number();
    let before = decoration_state(&app, buffer);
    let logs = app.plugins.logs(PLUGIN);
    let params = decorations_params(&app, DecorationScope::All, vec![highlight()]);

    let redraw =
        app.handle_plugin_host_request(PLUGIN, Value::Null, "editor.set_decorations", params);

    assert!(!redraw);
    let mut expected_logs = logs;
    expected_logs.extend([
        "denied editor.decorations".to_string(),
        "editor.decorations is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected_logs);
    assert_eq!(decoration_state(&app, buffer), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejected_decoration_updates_leave_existing_decorations_unchanged() {
    let mut app = app();
    set_decorations(&mut app, all_decoration_kinds()).unwrap();
    let buffer = app.editor.buffer_number();
    let before = decoration_state(&app, buffer);

    let error =
        set_decorations_scoped(&mut app, DecorationScope::Visual, vec![sign()]).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(decoration_state(&app, buffer), before);

    let error = set_decorations(
        &mut app,
        vec![Decoration::Sign {
            line: 0,
            text: "ab".to_string(),
            group: None,
            style: Some(DecorationStyle::Error),
        }],
    )
    .unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(decoration_state(&app, buffer), before);

    let mut stale = decorations_params(&app, DecorationScope::All, Vec::new());
    stale["revision"] = json!(app.editor.buffer_revision() + 1);
    let error = app
        .handle_plugin_request(PLUGIN, "editor.set_decorations", stale)
        .unwrap_err();
    assert_eq!(error.code, STALE_REVISION);
    assert_eq!(decoration_state(&app, buffer), before);
}

#[test]
fn decorations_recover_after_exceeding_the_count_limit() {
    let mut app = app();
    set_decorations(&mut app, vec![highlight(); MAX_PLUGIN_DECORATIONS]).unwrap();
    let buffer = app.editor.buffer_number();
    let stored = app.plugin_decorations.spans(buffer, &[0]);
    assert_eq!(stored.len(), MAX_PLUGIN_DECORATIONS);

    let error =
        set_decorations(&mut app, vec![highlight(); MAX_PLUGIN_DECORATIONS + 1]).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(app.plugin_decorations.spans(buffer, &[0]), stored);

    set_decorations(&mut app, vec![sign()]).unwrap();
    assert!(app.plugin_decorations.spans(buffer, &[0]).is_empty());
    assert!(app.plugin_decorations.has_signs(buffer));
}
