use kawi_plugin::{
    Decoration, DecorationScope, DecorationStyle, Position, SetDecorationsParams,
    SetStatuslineParams, StatuslineSegment, INVALID_PARAMS, MAX_PLUGIN_STATUSLINE_SEGMENTS,
    STALE_REVISION,
};
use serde_json::json;

use super::common::*;

mod decorations;

fn set_decorations(
    app: &mut crate::app::App,
    decorations: Vec<Decoration>,
) -> Result<serde_json::Value, kawi_plugin::RpcError> {
    set_decorations_scoped(app, DecorationScope::All, decorations)
}

fn set_decorations_scoped(
    app: &mut crate::app::App,
    scope: DecorationScope,
    decorations: Vec<Decoration>,
) -> Result<serde_json::Value, kawi_plugin::RpcError> {
    app.handle_plugin_request(
        "visual",
        "editor.set_decorations",
        decorations_params(app, scope, decorations),
    )
}

fn decorations_params(
    app: &crate::app::App,
    scope: DecorationScope,
    decorations: Vec<Decoration>,
) -> serde_json::Value {
    let params = SetDecorationsParams {
        buffer: app.editor.buffer_number() as u64,
        revision: app.editor.buffer_revision(),
        scope,
        decorations,
    };
    serde_json::to_value(params).unwrap()
}

fn highlight() -> Decoration {
    Decoration::Highlight {
        start: Position {
            line: 0,
            byte_column: 0,
        },
        end: Position {
            line: 0,
            byte_column: 4,
        },
        group: None,
        style: Some(DecorationStyle::Info),
    }
}

fn sign() -> Decoration {
    Decoration::Sign {
        line: 0,
        text: "!".to_string(),
        group: None,
        style: Some(DecorationStyle::Error),
    }
}

#[test]
fn stores_highlights_virtual_text_and_signs() {
    let mut app = app();
    set_decorations(
        &mut app,
        vec![
            Decoration::Highlight {
                start: Position {
                    line: 0,
                    byte_column: 0,
                },
                end: Position {
                    line: 0,
                    byte_column: 4,
                },
                group: None,
                style: Some(DecorationStyle::Info),
            },
            Decoration::VirtualText {
                line: 0,
                text: "note".to_string(),
                group: None,
                style: Some(DecorationStyle::Muted),
            },
            Decoration::Sign {
                line: 0,
                text: "!".to_string(),
                group: None,
                style: Some(DecorationStyle::Error),
            },
        ],
    )
    .unwrap();
    let buffer = app.editor.buffer_number();
    assert_eq!(app.plugin_decorations.spans(buffer, &[0]).len(), 1);
    assert_eq!(
        app.plugin_decorations.virtual_texts(buffer, &[0])[0].len(),
        1
    );
    assert!(app.plugin_decorations.has_signs(buffer));
}

#[test]
fn visual_scope_preserves_signs() {
    let mut app = app();
    set_decorations_scoped(&mut app, DecorationScope::Signs, vec![sign()]).unwrap();
    set_decorations_scoped(&mut app, DecorationScope::Visual, vec![highlight()]).unwrap();
    let buffer = app.editor.buffer_number();
    assert_eq!(app.plugin_decorations.spans(buffer, &[0]).len(), 1);
    assert!(app.plugin_decorations.has_signs(buffer));
}

#[test]
fn signs_scope_preserves_visuals() {
    let mut app = app();
    set_decorations_scoped(&mut app, DecorationScope::Visual, vec![highlight()]).unwrap();
    set_decorations_scoped(&mut app, DecorationScope::Signs, vec![sign()]).unwrap();
    let buffer = app.editor.buffer_number();
    assert_eq!(app.plugin_decorations.spans(buffer, &[0]).len(), 1);
    assert!(app.plugin_decorations.has_signs(buffer));
}

#[test]
fn all_scope_replaces_visuals_and_signs() {
    let mut app = app();
    set_decorations_scoped(&mut app, DecorationScope::Visual, vec![highlight()]).unwrap();
    set_decorations_scoped(&mut app, DecorationScope::Signs, vec![sign()]).unwrap();
    set_decorations_scoped(&mut app, DecorationScope::All, Vec::new()).unwrap();
    let buffer = app.editor.buffer_number();
    assert!(app.plugin_decorations.spans(buffer, &[0]).is_empty());
    assert!(!app.plugin_decorations.has_signs(buffer));
}

#[test]
fn visual_scope_rebases_existing_signs_after_an_edit() {
    let mut app = app();
    set_decorations_scoped(&mut app, DecorationScope::Signs, vec![sign()]).unwrap();
    app.editor.apply(kawi_editor::Action::OpenLineAbove);
    set_decorations_scoped(
        &mut app,
        DecorationScope::Visual,
        vec![Decoration::Highlight {
            start: Position {
                line: 1,
                byte_column: 0,
            },
            end: Position {
                line: 1,
                byte_column: 5,
            },
            group: None,
            style: Some(DecorationStyle::Info),
        }],
    )
    .unwrap();
    let buffer = app.editor.buffer_number();
    assert!(app.plugin_decorations.signs(buffer, &[1])[0].is_some());
    assert_eq!(app.plugin_decorations.spans(buffer, &[1]).len(), 1);
}

#[test]
fn poll_plugins_rebases_decorations_after_an_edit() {
    let mut app = app();
    set_decorations_scoped(&mut app, DecorationScope::All, vec![sign()]).unwrap();
    app.editor.apply(kawi_editor::Action::OpenLineAbove);
    assert!(app.poll_plugins());
    let buffer = app.editor.buffer_number();
    assert!(app.plugin_decorations.signs(buffer, &[1])[0].is_some());
}

#[test]
fn rejects_decoration_outside_scope() {
    let mut app = app();
    let error =
        set_decorations_scoped(&mut app, DecorationScope::Visual, vec![sign()]).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
    let error =
        set_decorations_scoped(&mut app, DecorationScope::Signs, vec![highlight()]).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
}

#[test]
fn rejects_stale_revisions_and_invalid_sign_text() {
    let mut app = app();
    let error = app
        .handle_plugin_request(
            "visual",
            "editor.set_decorations",
            json!({
                "buffer": app.editor.buffer_number(),
                "revision": app.editor.buffer_revision() + 1,
                "decorations": []
            }),
        )
        .unwrap_err();
    assert_eq!(error.code, STALE_REVISION);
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
}

#[test]
fn stores_and_replaces_statusline_segments() {
    let mut app = app();
    let set = |app: &mut crate::app::App, text: &str| {
        let params = SetStatuslineParams {
            segments: vec![StatuslineSegment {
                text: text.to_string(),
                style: DecorationStyle::Info,
                priority: 0,
            }],
        };
        app.handle_plugin_request(
            "visual",
            "ui.set_statusline",
            serde_json::to_value(params).unwrap(),
        )
        .unwrap();
    };
    set(&mut app, "one");
    set(&mut app, "two");
    let segments = app.plugin_statusline.segments();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, "two");
    app.plugin_statusline.remove_plugin("visual");
    assert!(app.plugin_statusline.segments().is_empty());
}

#[test]
fn rejects_oversized_statusline_payloads() {
    let mut app = app();
    let params = SetStatuslineParams {
        segments: (0..17)
            .map(|_| StatuslineSegment {
                text: "x".to_string(),
                style: DecorationStyle::Info,
                priority: 0,
            })
            .collect(),
    };
    let error = app
        .handle_plugin_request(
            "visual",
            "ui.set_statusline",
            serde_json::to_value(params).unwrap(),
        )
        .unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
}

#[test]
fn rejected_statusline_payload_preserves_existing_segments_and_recovers() {
    let mut app = app();
    let params = |text: &str| {
        serde_json::to_value(SetStatuslineParams {
            segments: vec![StatuslineSegment {
                text: text.to_string(),
                style: DecorationStyle::Info,
                priority: 0,
            }],
        })
        .unwrap()
    };
    app.handle_plugin_request("visual", "ui.set_statusline", params("kept"))
        .expect("baseline statusline");
    let blocked = serde_json::to_value(SetStatuslineParams {
        segments: (0..=MAX_PLUGIN_STATUSLINE_SEGMENTS)
            .map(|_| StatuslineSegment {
                text: "x".to_string(),
                style: DecorationStyle::Info,
                priority: 0,
            })
            .collect(),
    })
    .unwrap();
    let error = app
        .handle_plugin_request("visual", "ui.set_statusline", blocked)
        .unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
    let segments = app.plugin_statusline.segments();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, "kept");
    app.handle_plugin_request("visual", "ui.set_statusline", params("recovered"))
        .expect("recovered statusline");
    let segments = app.plugin_statusline.segments();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, "recovered");
}
