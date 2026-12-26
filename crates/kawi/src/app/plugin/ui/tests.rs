use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use serde_json::json;

mod prompt;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn input_params() -> UiInputParams {
    UiInputParams {
        title: "Name".to_string(),
        placeholder: None,
        value: None,
        max_length: None,
    }
}

fn select_params() -> UiSelectParams {
    UiSelectParams {
        title: "Pick".to_string(),
        options: vec!["alpha".to_string(), "beta".to_string()],
        selected: None,
    }
}

fn progress_params() -> UiProgressStartParams {
    UiProgressStartParams {
        title: "Index".to_string(),
        message: Some("working".to_string()),
        fraction: Some(0.5),
    }
}

#[test]
fn input_prompt_returns_typed_text() {
    let mut ui = PluginUi::default();
    ui.open_input("demo", json!(7), input_params()).unwrap();
    for character in "abc".chars() {
        assert!(ui.handle_key(key(KeyCode::Char(character))).is_none());
    }
    let completion = ui.handle_key(key(KeyCode::Enter)).unwrap();
    assert_eq!(completion.plugin, "demo");
    assert_eq!(completion.request, json!(7));
    assert_eq!(completion.outcome, UiPromptOutcome::Text("abc".to_string()));
    assert!(!ui.has_prompt());
}

#[test]
fn input_prompt_respects_max_length() {
    let mut ui = PluginUi::default();
    ui.open_input(
        "demo",
        json!(1),
        UiInputParams {
            max_length: Some(2),
            value: Some("ab".to_string()),
            ..input_params()
        },
    )
    .unwrap();
    ui.handle_key(key(KeyCode::Char('c')));
    let completion = ui.handle_key(key(KeyCode::Enter)).unwrap();
    assert_eq!(completion.outcome, UiPromptOutcome::Text("ab".to_string()));
}

#[test]
fn input_prompt_cancels() {
    let mut ui = PluginUi::default();
    ui.open_input("demo", json!(1), input_params()).unwrap();
    let completion = ui.handle_key(key(KeyCode::Esc)).unwrap();
    assert_eq!(completion.outcome, UiPromptOutcome::Canceled);
}

#[test]
fn select_prompt_returns_the_chosen_option() {
    let mut ui = PluginUi::default();
    ui.open_select(
        "demo",
        json!(1),
        UiSelectParams {
            selected: Some(1),
            ..select_params()
        },
    )
    .unwrap();
    let completion = ui.handle_key(key(KeyCode::Enter)).unwrap();
    assert_eq!(
        completion.outcome,
        UiPromptOutcome::Selected("beta".to_string())
    );
}

#[test]
fn select_prompt_cancels() {
    let mut ui = PluginUi::default();
    ui.open_select("demo", json!(1), select_params()).unwrap();
    let completion = ui.handle_key(key(KeyCode::Esc)).unwrap();
    assert_eq!(completion.outcome, UiPromptOutcome::Canceled);
}

#[test]
fn confirm_prompt_returns_a_boolean() {
    let mut ui = PluginUi::default();
    ui.open_confirm(
        "demo",
        json!(1),
        UiConfirmParams {
            title: "Continue".to_string(),
            message: None,
        },
    )
    .unwrap();
    let completion = ui.handle_key(key(KeyCode::Char('y'))).unwrap();
    assert_eq!(completion.outcome, UiPromptOutcome::Confirmed(true));

    ui.open_confirm(
        "demo",
        json!(2),
        UiConfirmParams {
            title: "Continue".to_string(),
            message: None,
        },
    )
    .unwrap();
    let completion = ui.handle_key(key(KeyCode::Char('n'))).unwrap();
    assert_eq!(completion.outcome, UiPromptOutcome::Confirmed(false));
}

#[test]
fn progress_updates_and_finishes() {
    let mut ui = PluginUi::default();
    let id = ui.start_progress("demo", progress_params()).unwrap();
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: working 50% [plugin.cancel]")
    );
    assert!(!ui
        .update_progress(UiProgressUpdateParams {
            id,
            message: Some("half".to_string()),
            fraction: Some(0.25),
        })
        .unwrap());
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: half 25% [plugin.cancel]")
    );
    ui.finish_progress(UiProgressFinishParams { id }).unwrap();
    assert!(ui.progress_text().is_none());
}

#[test]
fn progress_can_be_canceled() {
    let mut ui = PluginUi::default();
    let id = ui.start_progress("demo", progress_params()).unwrap();
    assert_eq!(ui.cancel_progress(), Some(("demo".to_string(), id)));
    assert!(ui.progress_text().is_none());
    assert!(ui
        .update_progress(UiProgressUpdateParams {
            id,
            message: None,
            fraction: None,
        })
        .unwrap());
    assert!(ui.finish_progress(UiProgressFinishParams { id }).is_ok());
}

#[test]
fn prompts_queue_and_progress_coexists() {
    let mut ui = PluginUi::default();
    ui.open_input("demo", json!(1), input_params()).unwrap();
    ui.open_confirm(
        "demo",
        json!(2),
        UiConfirmParams {
            title: "Continue".to_string(),
            message: None,
        },
    )
    .unwrap();
    assert!(ui.prompt().is_some());
    let completion = ui.handle_key(key(KeyCode::Esc)).expect("prompt completed");
    assert_eq!(completion.plugin, "demo");
    assert_eq!(completion.request, json!(1));
    assert!(matches!(completion.outcome, UiPromptOutcome::Canceled));
    assert!(ui.prompt().is_some());
    ui.handle_key(key(KeyCode::Esc)).unwrap();
    assert!(ui.prompt().is_none());
    ui.start_progress("demo", progress_params()).unwrap();
    ui.start_progress("demo", progress_params()).unwrap();
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: working 50% [plugin.cancel] | Index: working 50% [plugin.cancel]")
    );
}

#[test]
fn rejects_invalid_progress_fractions() {
    let mut ui = PluginUi::default();
    for fraction in [-0.1, 1.1, f32::NAN] {
        assert_eq!(
            ui.start_progress(
                "demo",
                UiProgressStartParams {
                    fraction: Some(fraction),
                    ..progress_params()
                },
            )
            .unwrap_err()
            .code,
            kawi_plugin::INVALID_PARAMS
        );
    }
}

#[test]
fn rejects_invalid_input_limits() {
    for max_length in [0, 4097] {
        let mut ui = PluginUi::default();
        assert_eq!(
            ui.open_input(
                "demo",
                json!(1),
                UiInputParams {
                    max_length: Some(max_length),
                    ..input_params()
                },
            )
            .unwrap_err()
            .code,
            kawi_plugin::INVALID_PARAMS
        );
    }
}

#[test]
fn rejects_duplicate_select_options() {
    let mut ui = PluginUi::default();
    assert_eq!(
        ui.open_select(
            "demo",
            json!(1),
            UiSelectParams {
                options: vec!["alpha".to_string(), "alpha".to_string()],
                ..select_params()
            },
        )
        .unwrap_err()
        .code,
        kawi_plugin::INVALID_PARAMS
    );
    assert!(!ui.has_prompt());
}

#[test]
fn rejects_oversized_select_options() {
    let mut ui = PluginUi::default();
    assert_eq!(
        ui.open_select(
            "demo",
            json!(1),
            UiSelectParams {
                options: vec!["x".repeat(513)],
                ..select_params()
            },
        )
        .unwrap_err()
        .code,
        kawi_plugin::INVALID_PARAMS
    );
    assert!(!ui.has_prompt());
}

#[test]
fn removing_a_plugin_clears_its_ui() {
    let mut ui = PluginUi::default();
    ui.open_input("demo", json!(4), input_params()).unwrap();
    ui.start_progress("demo", progress_params()).unwrap();
    assert_eq!(
        ui.remove_plugin("demo"),
        vec![("demo".to_string(), json!(4))]
    );
    assert!(!ui.has_prompt());
    assert!(ui.progress_text().is_none());
}

#[test]
fn progress_updates_and_finishes_require_the_owner() {
    let mut ui = PluginUi::default();
    let id = ui.start_progress("demo", progress_params()).unwrap();
    let update = UiProgressUpdateParams {
        id,
        message: Some("forged".to_string()),
        fraction: None,
    };
    assert_eq!(
        ui.update_progress_for("other", update).unwrap_err().code,
        kawi_plugin::PROGRESS_NOT_FOUND
    );
    assert_eq!(
        ui.finish_progress_for("other", UiProgressFinishParams { id })
            .unwrap_err()
            .code,
        kawi_plugin::PROGRESS_NOT_FOUND
    );
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: working 50% [plugin.cancel]")
    );
    ui.finish_progress_for("demo", UiProgressFinishParams { id })
        .unwrap();
    assert!(ui.progress_text().is_none());
}

#[test]
fn plugins_keep_independent_progress() {
    let mut ui = PluginUi::default();
    let first = ui.start_progress("first", progress_params()).unwrap();
    let second = ui.start_progress("second", progress_params()).unwrap();
    assert_ne!(first, second);
    ui.remove_plugin("first");
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: working 50% [plugin.cancel]")
    );
    ui.update_progress_for(
        "second",
        UiProgressUpdateParams {
            id: second,
            message: Some("still here".to_string()),
            fraction: None,
        },
    )
    .unwrap();
    assert_eq!(
        ui.progress_text().as_deref(),
        Some("Index: still here 50% [plugin.cancel]")
    );
}

#[test]
fn foreground_requests_obey_the_focus_limit() {
    let mut ui = PluginUi::default();
    for request in 0..MAX_UI_FOCUS {
        ui.open_input("demo", json!(request), input_params())
            .unwrap();
    }
    let error = ui
        .open_input("demo", json!(MAX_UI_FOCUS), input_params())
        .unwrap_err();
    assert_eq!(error.code, kawi_plugin::UI_LIMIT);
}

#[test]
fn handles_obey_the_handle_limit() {
    let mut ui = PluginUi::default();
    for _ in 0..handles::MAX_UI_HANDLES {
        ui.start_progress("demo", progress_params()).unwrap();
    }
    let error = ui.start_progress("demo", progress_params()).unwrap_err();
    assert_eq!(error.code, kawi_plugin::UI_LIMIT);
}

#[test]
fn a_handle_can_be_allocated_after_one_is_released() {
    let mut ui = PluginUi::default();
    let ids = (0..handles::MAX_UI_HANDLES)
        .map(|_| ui.start_progress("demo", progress_params()).unwrap())
        .collect::<Vec<_>>();
    let error = ui.start_progress("demo", progress_params()).unwrap_err();
    assert_eq!(error.code, kawi_plugin::UI_LIMIT);
    ui.finish_progress(UiProgressFinishParams { id: ids[0] })
        .unwrap();
    let recovered = ui.start_progress("demo", progress_params()).unwrap();
    assert!(!ids.contains(&recovered));
    for id in ids.into_iter().skip(1).chain([recovered]) {
        ui.finish_progress(UiProgressFinishParams { id }).unwrap();
    }
    assert!(ui.progress_text().is_none());
}
