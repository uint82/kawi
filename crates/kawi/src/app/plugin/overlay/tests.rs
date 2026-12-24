use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_buffer::Buffer;
use kawi_plugin::{OverlayCloseReason, OVERLAY_NOT_FOUND};
use serde_json::json;

use crate::app::App;
use crate::keymap::Flavor;
use kawi_picker::PickerKind;

const PLUGIN: &str = "overlay";

fn app() -> App {
    App::new(Buffer::from_string("alpha"), Flavor::Vim)
}

fn open(app: &mut App, focus: bool) -> u64 {
    app.handle_plugin_request(
        PLUGIN,
        "ui.overlay_open",
        json!({
            "title": "Results",
            "status": "running",
            "anchor": "center",
            "height": 6,
            "focus": focus,
            "lines": [
                {"spans": [{"text": "one"}, {"text": " two", "style": "success"}]},
                {"spans": [{"text": "three"}]}
            ],
        }),
    )
    .expect("open overlay")
    .get("overlay")
    .and_then(serde_json::Value::as_u64)
    .expect("overlay id")
}

#[test]
fn overlay_opens_updates_and_closes() {
    let mut app = app();
    let id = open(&mut app, true);
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Results");
    assert_eq!(view.status, "running");
    assert_eq!(view.lines.len(), 2);
    assert!(view.focus);
    assert_eq!(app.plugin_overlay_rect().height, 6);

    app.handle_plugin_request(
        PLUGIN,
        "ui.overlay_update",
        json!({
            "overlay": id,
            "title": "Done",
            "status": "",
            "selected": 1,
            "scroll": 0,
            "lines": [{"spans": [{"text": "complete", "style": "accent"}]}],
        }),
    )
    .expect("update overlay");
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Done");
    assert_eq!(view.status, "");
    assert_eq!(view.selected, Some(1));
    assert_eq!(view.lines[0].spans[0].text, "complete");

    app.handle_plugin_request(PLUGIN, "ui.overlay_close", json!({"overlay": id}))
        .expect("close overlay");
    assert!(app.plugin_overlays.view().is_none());
}

#[test]
fn failed_update_does_not_queue_overlay_focus() {
    let mut app = app();
    let id = open(&mut app, true);
    assert!(app.close_plugin_overlay(OverlayCloseReason::Escape));
    let error = app
        .handle_plugin_request(
            PLUGIN,
            "ui.overlay_update",
            json!({"overlay": id, "focus": true}),
        )
        .unwrap_err();
    assert_eq!(error.code, OVERLAY_NOT_FOUND);
    assert!(!app.plugin_ui.has_overlay_focus(id));
}

#[test]
fn overlay_update_controls_focus() {
    let mut app = app();
    let id = open(&mut app, false);
    app.handle_plugin_request(
        PLUGIN,
        "ui.overlay_update",
        json!({"overlay": id, "focus": true}),
    )
    .expect("focus overlay");
    assert!(app.plugin_ui.has_overlay_focus(id));
    app.handle_plugin_request(
        PLUGIN,
        "ui.overlay_update",
        json!({"overlay": id, "focus": false}),
    )
    .expect("unfocus overlay");
    assert!(!app.plugin_ui.has_overlay_focus(id));
}

#[test]
fn overlay_close_queues_the_plugin_close_event() {
    let mut app = app();
    let id = open(&mut app, true);
    app.handle_plugin_request(PLUGIN, "ui.overlay_close", json!({"overlay": id}))
        .expect("close overlay");

    let result = app
        .handle_plugin_prompt_request(PLUGIN, &json!(6), "ui.overlay_wait", json!({"overlay": id}))
        .expect("wait result")
        .expect("closed event");
    assert_eq!(result["kind"], "closed");
    assert_eq!(result["value"], "plugin");
}

#[test]
fn overlays_coexist_and_are_owned_by_their_plugins() {
    let mut app = app();
    let first = open(&mut app, false);
    let second = app
        .handle_plugin_request(
            "other",
            "ui.overlay_open",
            json!({"title": "Other", "lines": []}),
        )
        .expect("open second overlay")
        .get("overlay")
        .and_then(serde_json::Value::as_u64)
        .expect("second overlay id");
    assert_ne!(first, second);
    assert_eq!(app.plugin_overlays.views().count(), 2);
    let error = app
        .handle_plugin_request(
            "other",
            "ui.overlay_update",
            json!({"overlay": first, "title": "Other"}),
        )
        .unwrap_err();
    assert_eq!(error.code, OVERLAY_NOT_FOUND);
    app.handle_plugin_request(
        PLUGIN,
        "ui.overlay_update",
        json!({"overlay": first, "title": "Updated"}),
    )
    .expect("owner update");
}

#[test]
fn focused_overlay_waits_below_a_prompt() {
    let mut app = app();
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(7),
        "ui.input",
        json!({"title": "Name", "value": ""}),
    );
    assert!(pending.is_none());
    let id = open(&mut app, true);
    let wait = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(8),
        "ui.overlay_wait",
        json!({"overlay": id}),
    );
    assert!(wait.is_none());

    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlays.view().is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(!app.plugin_ui.has_prompt());
    assert!(app.plugin_overlays.view().is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlays.view().is_none());
}

#[test]
fn picker_waits_behind_a_focused_overlay() {
    let mut app = app();
    let id = open(&mut app, true);
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(8),
        "ui.picker",
        json!({"title": "Pick", "items": [{"id": "a", "label": "Alpha"}]}),
    );
    assert!(pending.is_none());
    assert!(app.plugin_ui.picker().is_none());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlays.view().is_none());
    assert!(app.plugin_ui.picker().is_some());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_ui.picker().is_none());
    let closed = app
        .handle_plugin_prompt_request(PLUGIN, &json!(9), "ui.overlay_wait", json!({"overlay": id}))
        .expect("closed result")
        .expect("closed event");
    assert_eq!(closed["kind"], "closed");
}

#[test]
fn escape_close_reaches_a_waiter() {
    let mut app = app();
    let id = open(&mut app, true);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlays.view().is_none());

    let result = app
        .handle_plugin_prompt_request(PLUGIN, &json!(1), "ui.overlay_wait", json!({"overlay": id}))
        .expect("wait result")
        .expect("closed event");
    assert_eq!(result["kind"], "closed");
    assert_eq!(result["value"], "escape");
}

#[test]
fn closed_event_survives_another_plugins_overlay() {
    let mut app = app();
    let id = open(&mut app, true);
    assert!(app.close_plugin_overlay(OverlayCloseReason::Escape));
    app.handle_plugin_request(
        "other",
        "ui.overlay_open",
        json!({"title": "Other", "lines": []}),
    )
    .expect("open second overlay");

    let result = app
        .handle_plugin_prompt_request(PLUGIN, &json!(5), "ui.overlay_wait", json!({"overlay": id}))
        .expect("wait result")
        .expect("closed event");
    assert_eq!(result["kind"], "closed");
    assert_eq!(result["value"], "escape");
}

#[test]
fn wait_blocks_until_a_key_arrives() {
    let mut app = app();
    let id = open(&mut app, true);
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(2),
        "ui.overlay_wait",
        json!({"overlay": id}),
    );
    assert!(pending.is_none());

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlays.view().is_some());

    app.close_plugin_overlay(OverlayCloseReason::Command);
    assert!(app.plugin_overlays.view().is_none());
}

#[test]
fn picker_opens_and_selects_an_item() {
    let mut app = app();
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(3),
        "ui.picker",
        json!({
            "title": "Pick",
            "items": [
                {"id": "a", "label": "Alpha"},
                {"id": "b", "label": "Beta", "detail": "second"}
            ],
            "selected": 1,
        }),
    );
    assert!(pending.is_none());
    assert!(app.plugin_ui.picker().is_some());

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    assert!(!app.plugin_ui.has_prompt());
}

#[test]
fn picker_cancel_clears_the_prompt() {
    let mut app = app();
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(11),
        "ui.picker",
        json!({
            "title": "Pick",
            "items": [{"id": "a", "label": "Alpha"}],
        }),
    );
    assert!(pending.is_none());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(!app.plugin_ui.has_prompt());
}

#[test]
fn picker_rejects_empty_items() {
    let mut app = app();
    let result = app
        .handle_plugin_prompt_request(
            PLUGIN,
            &json!(4),
            "ui.picker",
            json!({"title": "Pick", "items": []}),
        )
        .expect("picker error")
        .unwrap_err();
    assert_eq!(result.code, kawi_plugin::INVALID_PARAMS);
}

#[test]
fn removing_a_closed_plugin_discards_its_queued_overlay_events() {
    let mut app = app();
    let id = open(&mut app, true);
    assert!(app.close_plugin_overlay(OverlayCloseReason::Escape));
    app.handle_plugin_request(
        "other",
        "ui.overlay_open",
        json!({"title": "Other", "lines": []}),
    )
    .expect("open second overlay");
    assert!(app.plugin_overlays.remove_plugin(PLUGIN).is_empty());
    let error = app
        .handle_plugin_prompt_request(PLUGIN, &json!(5), "ui.overlay_wait", json!({"overlay": id}))
        .expect("wait error")
        .unwrap_err();
    assert_eq!(error.code, kawi_plugin::OVERLAY_NOT_FOUND);
    assert!(app.plugin_overlays.view().is_some());
}

#[test]
fn native_picker_stays_above_plugin_requests() {
    let mut app = app();
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(12),
        "ui.input",
        json!({"title": "Name", "value": ""}),
    );
    assert!(pending.is_none());
    app.open_picker(PickerKind::Buffers)
        .expect("open native picker");
    assert!(app.picker.is_some());
    assert!(app.plugin_ui.has_prompt());

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.picker.is_none());
    assert!(app.plugin_ui.has_prompt());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(!app.plugin_ui.has_prompt());
}

#[test]
fn synthetic_keys_do_not_answer_plugin_requests() {
    let mut app = app();
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(13),
        "ui.input",
        json!({"title": "Name", "value": ""}),
    );
    assert!(pending.is_none());
    app.synthetic_input_depth += 1;
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    app.synthetic_input_depth -= 1;
    assert!(app.plugin_ui.has_prompt());
}

#[test]
fn queued_overlays_release_focus_in_order() {
    let mut app = app();
    let first = open(&mut app, true);
    let second = app
        .handle_plugin_request(
            PLUGIN,
            "ui.overlay_open",
            json!({"title": "Second", "focus": true, "lines": []}),
        )
        .expect("open second")
        .get("overlay")
        .and_then(serde_json::Value::as_u64)
        .expect("second id");
    assert_ne!(first, second);
    assert_eq!(
        app.plugin_ui.focused_overlay().map(|(_, id)| id),
        Some(first)
    );
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert_eq!(
        app.plugin_ui.focused_overlay().map(|(_, id)| id),
        Some(second)
    );
    assert_eq!(app.plugin_overlays.views().count(), 1);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_ui.focused_overlay().is_none());
}

#[test]
fn closed_overlay_wait_consumes_the_handle_once() {
    let mut app = app();
    let id = open(&mut app, true);
    app.handle_plugin_request(PLUGIN, "ui.overlay_close", json!({"overlay": id}))
        .expect("close");
    let error = app
        .handle_plugin_prompt_request(
            "other",
            &json!(14),
            "ui.overlay_wait",
            json!({"overlay": id}),
        )
        .expect("foreign wait")
        .unwrap_err();
    assert_eq!(error.code, OVERLAY_NOT_FOUND);
    let closed = app
        .handle_plugin_prompt_request(
            PLUGIN,
            &json!(15),
            "ui.overlay_wait",
            json!({"overlay": id}),
        )
        .expect("wait")
        .expect("closed event");
    assert_eq!(closed["kind"], "closed");
    let error = app
        .handle_plugin_prompt_request(
            PLUGIN,
            &json!(16),
            "ui.overlay_wait",
            json!({"overlay": id}),
        )
        .expect("stale wait")
        .unwrap_err();
    assert_eq!(error.code, OVERLAY_NOT_FOUND);
}

#[test]
fn native_dialog_hides_the_plugin_overlay() {
    let mut app = app();
    open(&mut app, true);
    app.open_picker(PickerKind::Buffers)
        .expect("open native picker");
    assert!(app.plugin_overlay_data().is_none());
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert!(app.plugin_overlay_data().is_some());
}

#[test]
fn command_mode_stays_above_a_queued_prompt() {
    let mut app = app();
    open(&mut app, true);
    let pending = app.handle_plugin_prompt_request(
        PLUGIN,
        &json!(17),
        "ui.input",
        json!({"title": "Name", "value": ""}),
    );
    assert!(pending.is_none());
    app.handle_key(KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE))
        .unwrap();
    assert!(app.editor.command_prompt().is_some());
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE))
        .unwrap();
    assert!(app.editor.command_prompt().is_some());
    assert!(app.plugin_ui.has_prompt());
}
