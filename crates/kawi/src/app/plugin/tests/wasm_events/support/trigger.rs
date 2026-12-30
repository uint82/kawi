use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use kawi_editor::PathAdoption;
use kawi_lsp::DiagnosticSeverity;
use kawi_plugin::{Capability, EffectiveCapabilities};

use super::PLUGIN;
use crate::app::App;
use crate::test_support::diagnostic;

pub(super) fn trigger(app: &mut App, root: &Path, event: &str) {
    trigger_stage(app, root, event, 0);
}

pub(super) fn trigger_stage(app: &mut App, root: &Path, event: &str, stage: usize) {
    match event {
        "buffer_opened" | "file_opened" => reopen_file(
            app,
            if stage == 0 {
                "opened.rs"
            } else {
                "opened-again.rs"
            },
            root,
        ),
        "buffer_closed" => {
            if stage > 0 {
                reopen_file(app, "closed-again.txt", root);
                app.poll_plugins();
            }
            let number = app.editor.buffer_number();
            app.editor.close_buffer(number, true).unwrap();
        }
        "buffer_changed" => {
            app.editor.apply(kawi_editor::Action::EnterInsert);
            app.editor.apply(kawi_editor::Action::InsertChar('x'));
            app.editor.apply(kawi_editor::Action::ExitInsert);
        }
        "file_saved" => app.plugins.file_saved(
            1,
            Some(if stage == 0 { "saved.rs" } else { "again.rs" }.to_string()),
            stage as u64 + 2,
        ),
        "buffer_enter" | "buffer_leave" => reopen_file(
            app,
            if stage == 0 {
                "entered.txt"
            } else {
                "entered-again.txt"
            },
            root,
        ),
        "cursor_moved" => {
            app.editor.set_cursor_position(0, 2 + stage);
        }
        "selection_changed" => {
            app.editor.set_selection_ends((0, 0), (0, 2 - stage));
        }
        "mode_changed" => assert!(app.editor.set_editor_mode(if stage == 0 {
            kawi_editor::Mode::Insert
        } else {
            kawi_editor::Mode::Normal
        })),
        "diagnostics_changed" => {
            let path = root.join("main.txt");
            app.problems.replace_lsp_test(
                "test",
                &path,
                vec![diagnostic(
                    0,
                    DiagnosticSeverity::Warning,
                    if stage == 0 { "check" } else { "check again" },
                )],
            );
        }
        "window_created" | "window_enter" | "window_leave" => {
            app.split_window(false, None).unwrap();
        }
        "window_closed" => {
            app.split_window(false, None).unwrap();
            app.poll_plugins();
            app.close_active_window(true).unwrap();
        }
        "focus_gained" => {
            sync_focus(app, None);
            let focus = (app.windows.active(), app.editor.buffer_number() as u64);
            sync_focus(app, Some(focus));
        }
        "focus_lost" => {
            if stage > 0 {
                let focus = (app.windows.active(), app.editor.buffer_number() as u64);
                sync_focus(app, Some(focus));
            }
            sync_focus(app, None);
        }
        "language_changed" => {
            let path = root.join(if stage == 0 { "main.rs" } else { "main.py" });
            app.editor.adopt_buffer_path(PathAdoption {
                number: 1,
                path: Some(path.to_string_lossy().into_owned()),
                source_hash: None,
                mark_clean: false,
            });
        }
        "user" => app.plugins.emit_user_event(
            "custom".to_string(),
            Some(if stage == 0 { "data" } else { "again" }.to_string()),
        ),
        _ => panic!("missing trigger for {event}"),
    }
}

fn reopen_file(app: &mut App, name: &str, root: &Path) {
    let path = root.join(name);
    fs::write(&path, "beta\n").unwrap();
    app.editor
        .open_file_buffer(path.to_str().unwrap())
        .expect("open file buffer");
}

fn sync_focus(app: &mut App, focus: Option<(u64, u64)>) {
    app.plugins
        .sync_plugin_state(&mut app.editor, &mut app.problems, &app.windows, focus);
}

pub(super) fn revoke_event_capability(app: &mut App, event: &str) {
    let capability = event_capability(event);
    let mut grants: BTreeMap<String, EffectiveCapabilities> = app.plugins.capabilities.snapshot();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&capability);
    app.plugins.capabilities.replace(grants);
}

fn event_capability(event: &str) -> Capability {
    match event {
        "buffer_enter" | "buffer_leave" => Capability::EditorBuffers,
        "cursor_moved" | "selection_changed" => Capability::EditorControl,
        "diagnostics_changed" => Capability::DiagnosticsRead,
        "window_created" | "window_enter" | "window_leave" | "window_closed" | "focus_gained"
        | "focus_lost" => Capability::EditorWindows,
        "user" => Capability::EditorAutocmds,
        _ => Capability::EditorRead,
    }
}
