use std::fs;

use serde_json::json;

use super::common::*;
use support::{invoke, load_plugin, run_event, run_recovery, wait_until, EVENTS, PLUGIN};

mod support;

#[test]
fn autocmd_callbacks_deliver_every_event() {
    for event in EVENTS {
        let label = run_event(event, false);
        assert_matches_event(event, &label);
    }
}

#[test]
fn revoking_the_event_capability_blocks_every_autocmd_callback() {
    for event in EVENTS {
        assert_eq!(
            run_event(event, true),
            "",
            "{event} delivered after capability revocation"
        );
    }
}

#[test]
fn restoring_the_event_capability_resumes_every_autocmd_callback() {
    for event in EVENTS {
        let label = run_recovery(event);
        assert!(
            !label.is_empty(),
            "{event} did not resume after restoring grant"
        );
    }
}

#[test]
fn stopping_the_plugin_clears_every_event_registration() {
    let root = temp_dir("wasm-event-stop");
    let mut app = app();
    load_plugin(&mut app, &root);
    for event in EVENTS {
        invoke(&mut app, "register-event", json!([event]));
    }
    wait_until(&mut app, |app| {
        app.plugins.registered_autocmds(PLUGIN).len() == EVENTS.len()
    });
    app.plugins.stop_plugin(PLUGIN);
    assert!(app.plugins.registered_autocmds(PLUGIN).is_empty());
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

fn assert_matches_event(event: &str, label: &str) {
    match event {
        "buffer_opened" => {
            assert!(label.starts_with("0:buffer_opened:2:"), "{label}");
            assert!(label.ends_with("/opened.rs:rust"), "{label}");
        }
        "file_opened" => {
            assert!(label.starts_with("0:file_opened:2:"), "{label}");
            assert!(label.ends_with("/opened.rs"), "{label}");
        }
        "buffer_closed" => assert_eq!(label, "0:buffer_closed:1:"),
        "buffer_changed" => assert!(label.starts_with("0:buffer_changed:1:"), "{label}"),
        "file_saved" => assert_eq!(label, "0:1:saved.rs"),
        "buffer_enter" => {
            assert!(label.starts_with("0:buffer_enter:2:"), "{label}");
            assert!(label.ends_with("/entered.txt"), "{label}");
        }
        "buffer_leave" => assert_eq!(label, "0:buffer_leave:1:"),
        "cursor_moved" => assert_eq!(label, "0:cursor_moved:1:0:2"),
        "selection_changed" => assert_eq!(label, "0:selection_changed:1:0-2"),
        "mode_changed" => assert!(label.starts_with("0:mode_changed:1:"), "{label}"),
        "diagnostics_changed" => {
            assert!(label.starts_with("0:diagnostics_changed:1:"), "{label}");
            assert!(label.ends_with("/main.txt:1"), "{label}");
        }
        "window_created" => assert_eq!(label, "0:window_created:2:1"),
        "window_enter" => assert_eq!(label, "0:window_enter:2:1"),
        "window_leave" => assert_eq!(label, "0:window_leave:1:1"),
        "window_closed" => assert_eq!(label, "0:window_closed:2:1"),
        "focus_gained" => assert_eq!(label, "0:focus_gained:1:1"),
        "focus_lost" => assert_eq!(label, "0:focus_lost:1:1"),
        "language_changed" => assert_eq!(label, "0:language:rust"),
        "user" => assert_eq!(label, "0:user:custom:data"),
        _ => panic!("unexpected event {event}"),
    }
}
