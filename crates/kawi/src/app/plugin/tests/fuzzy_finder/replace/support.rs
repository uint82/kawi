use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_plugin::{Capability, Scope};

use super::super::{press, wait_until};
use crate::app::App;

pub(super) fn search(app: &mut App, query: &str, matches: usize) {
    press(app, ' ');
    press(app, 'p');
    press(app, 'g');
    wait_until(app, |app| {
        app.plugin_overlays
            .view()
            .is_some_and(|view| view.title == "Grep: " && view.status == "0 matches | 0/0 | idle")
    });
    for key in query.chars() {
        press(app, key);
    }
    let expected_status = format!("{matches} matches | 1/{matches} | complete");
    wait_until(app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == format!("Grep: {query}") && view.status == expected_status
        })
    });
}

pub(super) fn wait_prompt(app: &mut App) {
    wait_until(app, |app| app.plugin_ui.has_prompt());
}

pub(super) fn answer_input(app: &mut App, text: &str) {
    wait_prompt(app);
    for key in text.chars() {
        press_prompt_key(app, KeyCode::Char(key), KeyModifiers::NONE);
    }
    press_prompt_key(app, KeyCode::Enter, KeyModifiers::NONE);
    app.poll_plugins();
}

pub(super) fn press_prompt_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers))
        .expect("plugin prompt key");
}

pub(super) fn wait_marked(app: &mut App, marked: usize) {
    wait_until(app, |app| {
        app.plugin_overlays
            .view()
            .is_some_and(|view| view.status.contains(&format!("{marked} marked")))
    });
}

pub(super) fn last_notice(app: &App) -> String {
    match app.last_message() {
        Some(message) => message.to_owned(),
        None => app.pager_lines().expect("summary").concat(),
    }
}

pub(super) fn buffer_text(app: &App, name: &str) -> Option<String> {
    let info = app.editor.buffer_infos().into_iter().find(|info| {
        info.path
            .as_deref()
            .is_some_and(|path| Path::new(path).file_name().is_some_and(|file| file == name))
    })?;
    app.editor
        .buffer_snapshot(info.number)
        .map(|text| text.to_string())
}

pub(super) fn restrict_buffer_writes(app: &mut App, file: &str) {
    let mut grants = app.plugins.capabilities.snapshot();
    let scope = grants
        .get_mut(super::super::PLUGIN)
        .expect("plugin grants")
        .granted
        .get_mut(&Capability::EditorBuffersWrite)
        .expect("buffer write grant");
    *scope = Scope::Paths(vec![format!("$WORKSPACE/{file}")]);
    app.plugins.capabilities.replace(grants);
}
