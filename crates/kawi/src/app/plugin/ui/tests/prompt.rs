use crossterm::event::KeyCode;
use kawi_buffer::Buffer;
use kawi_plugin::{
    PluginHostEvent, PluginStatus, RpcError, UiConfirmParams, UiPromptOutcome, UiSelectParams,
};
use serde_json::json;

use super::super::handles::MAX_UI_FOCUS;
use super::super::{PluginUi, PromptCompletion};
use super::{input_params, key, select_params};
use crate::app::App;
use crate::keymap::Flavor;

#[derive(Clone, Copy)]
enum PromptKind {
    Confirm,
    Input,
    Select,
}

fn open_prompt(
    ui: &mut PluginUi,
    plugin: &str,
    request: u64,
    kind: PromptKind,
) -> Result<(), RpcError> {
    match kind {
        PromptKind::Confirm => ui.open_confirm(
            plugin,
            json!(request),
            UiConfirmParams {
                title: "Continue".to_string(),
                message: None,
            },
        ),
        PromptKind::Input => ui.open_input(plugin, json!(request), input_params()),
        PromptKind::Select => ui.open_select(plugin, json!(request), select_params()),
    }
}

fn submit_prompt(ui: &mut PluginUi, kind: PromptKind) -> Option<PromptCompletion> {
    match kind {
        PromptKind::Confirm => ui.handle_key(key(KeyCode::Char('y'))),
        PromptKind::Input => {
            ui.handle_key(key(KeyCode::Char('o')));
            ui.handle_key(key(KeyCode::Char('k')));
            ui.handle_key(key(KeyCode::Enter))
        }
        PromptKind::Select => ui.handle_key(key(KeyCode::Enter)),
    }
}

fn submitted_outcome(kind: PromptKind) -> UiPromptOutcome {
    match kind {
        PromptKind::Confirm => UiPromptOutcome::Confirmed(true),
        PromptKind::Input => UiPromptOutcome::Text("ok".to_string()),
        PromptKind::Select => UiPromptOutcome::Selected("alpha".to_string()),
    }
}

fn assert_prompt_recovers_after_the_focus_limit(kind: PromptKind) {
    let mut ui = PluginUi::default();
    for request in 0..MAX_UI_FOCUS as u64 {
        open_prompt(&mut ui, "demo", request, kind).unwrap();
    }
    let error = open_prompt(&mut ui, "demo", MAX_UI_FOCUS as u64, kind).unwrap_err();
    assert_eq!(error.code, kawi_plugin::UI_LIMIT);

    let canceled = ui
        .handle_key(key(KeyCode::Esc))
        .expect("cancel front prompt");
    assert_eq!(canceled.request, json!(0));
    open_prompt(&mut ui, "demo", MAX_UI_FOCUS as u64, kind).expect("prompt after completing one");
    for request in 1..MAX_UI_FOCUS as u64 {
        let completion = ui
            .handle_key(key(KeyCode::Esc))
            .expect("drain queued prompt");
        assert_eq!(completion.request, json!(request));
    }
    let completion = submit_prompt(&mut ui, kind).expect("submit recovered prompt");
    assert_eq!(completion.plugin, "demo");
    assert_eq!(completion.request, json!(MAX_UI_FOCUS as u64));
    assert_eq!(completion.outcome, submitted_outcome(kind));
    assert!(!ui.has_prompt());
}

#[test]
fn confirm_prompt_recovers_after_the_focus_limit() {
    assert_prompt_recovers_after_the_focus_limit(PromptKind::Confirm);
}

#[test]
fn input_prompt_recovers_after_the_focus_limit() {
    assert_prompt_recovers_after_the_focus_limit(PromptKind::Input);
}

#[test]
fn select_prompt_recovers_after_the_focus_limit() {
    assert_prompt_recovers_after_the_focus_limit(PromptKind::Select);
}

#[test]
fn confirm_answers_are_isolated_between_plugins() {
    let mut ui = PluginUi::default();
    open_prompt(&mut ui, "first", 1, PromptKind::Confirm).unwrap();
    open_prompt(&mut ui, "second", 2, PromptKind::Confirm).unwrap();

    let first = ui
        .handle_key(key(KeyCode::Char('y')))
        .expect("first confirm");
    assert_eq!(first.plugin, "first");
    assert_eq!(first.request, json!(1));
    assert_eq!(first.outcome, UiPromptOutcome::Confirmed(true));
    assert!(ui.has_prompt());

    let second = ui
        .handle_key(key(KeyCode::Char('n')))
        .expect("second confirm");
    assert_eq!(second.plugin, "second");
    assert_eq!(second.request, json!(2));
    assert_eq!(second.outcome, UiPromptOutcome::Confirmed(false));
    assert!(!ui.has_prompt());
}

#[test]
fn input_answers_are_isolated_between_plugins() {
    let mut ui = PluginUi::default();
    open_prompt(&mut ui, "first", 1, PromptKind::Input).unwrap();
    open_prompt(&mut ui, "second", 2, PromptKind::Input).unwrap();

    assert!(ui.handle_key(key(KeyCode::Char('a'))).is_none());
    let first = ui.handle_key(key(KeyCode::Enter)).expect("first input");
    assert_eq!(first.plugin, "first");
    assert_eq!(first.request, json!(1));
    assert_eq!(first.outcome, UiPromptOutcome::Text("a".to_string()));
    assert!(ui.has_prompt());

    let second = ui.handle_key(key(KeyCode::Enter)).expect("second input");
    assert_eq!(second.plugin, "second");
    assert_eq!(second.request, json!(2));
    assert_eq!(second.outcome, UiPromptOutcome::Text(String::new()));
    assert!(!ui.has_prompt());
}

#[test]
fn select_answers_are_isolated_between_plugins() {
    let mut ui = PluginUi::default();
    open_prompt(&mut ui, "first", 1, PromptKind::Select).unwrap();
    ui.open_select(
        "second",
        json!(2),
        UiSelectParams {
            selected: Some(1),
            ..select_params()
        },
    )
    .unwrap();

    let first = ui.handle_key(key(KeyCode::Enter)).expect("first select");
    assert_eq!(first.plugin, "first");
    assert_eq!(first.request, json!(1));
    assert_eq!(
        first.outcome,
        UiPromptOutcome::Selected("alpha".to_string())
    );
    assert!(ui.has_prompt());

    let second = ui.handle_key(key(KeyCode::Enter)).expect("second select");
    assert_eq!(second.plugin, "second");
    assert_eq!(second.request, json!(2));
    assert_eq!(
        second.outcome,
        UiPromptOutcome::Selected("beta".to_string())
    );
    assert!(!ui.has_prompt());
}

#[test]
fn overlay_update_recovers_after_the_focus_limit() {
    let mut app = App::new(Buffer::from_string("alpha"), Flavor::Vim);
    let id = app
        .handle_plugin_request(
            "demo",
            "ui.overlay_open",
            json!({"title": "Before", "focus": false, "lines": []}),
        )
        .expect("open overlay")
        .get("overlay")
        .and_then(serde_json::Value::as_u64)
        .expect("overlay id");
    for request in 0..MAX_UI_FOCUS as u64 {
        open_prompt(&mut app.plugin_ui, "demo", request, PromptKind::Confirm).unwrap();
    }

    let error = app
        .handle_plugin_request(
            "demo",
            "ui.overlay_update",
            json!({"overlay": id, "title": "Blocked", "focus": true}),
        )
        .unwrap_err();
    assert_eq!(error.code, kawi_plugin::UI_LIMIT);
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Before");
    assert!(!view.focus);
    assert!(!app.plugin_ui.has_overlay_focus(id));

    let canceled = app
        .plugin_ui
        .handle_key(key(KeyCode::Esc))
        .expect("cancel front prompt");
    assert_eq!(canceled.request, json!(0));
    app.handle_plugin_request(
        "demo",
        "ui.overlay_update",
        json!({"overlay": id, "title": "Recovered", "focus": true}),
    )
    .expect("update after focus is freed");
    let view = app.plugin_overlays.view().expect("overlay view");
    assert_eq!(view.title, "Recovered");
    assert!(view.focus);
    assert!(app.plugin_ui.has_overlay_focus(id));
}

#[test]
fn stopping_a_plugin_clears_all_prompt_types_and_keeps_another_plugins_prompt() {
    let mut app = App::new(Buffer::from_string("alpha"), Flavor::Vim);
    for (offset, kind) in [PromptKind::Confirm, PromptKind::Input, PromptKind::Select]
        .into_iter()
        .enumerate()
    {
        open_prompt(&mut app.plugin_ui, "first", offset as u64 + 1, kind).unwrap();
    }
    open_prompt(&mut app.plugin_ui, "second", 9, PromptKind::Select).unwrap();

    for _ in 0..2 {
        app.handle_plugin_event(PluginHostEvent::StatusChanged {
            plugin: "first".to_string(),
            status: PluginStatus::Stopped,
        });
    }

    assert!(app.plugin_ui.has_prompt());
    let completion =
        submit_prompt(&mut app.plugin_ui, PromptKind::Select).expect("second plugin prompt");
    assert_eq!(completion.plugin, "second");
    assert_eq!(completion.request, json!(9));
    assert_eq!(
        completion.outcome,
        UiPromptOutcome::Selected("alpha".to_string())
    );
    assert!(!app.plugin_ui.has_prompt());
    assert!(!app.plugin_ui.has_foreground());
}
