use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{loaded, press, wait_until, PLUGIN};

const TITLE_PREFIX: &str = "Find Files: ";
const COMPLETE_SUFFIX: &str = "| complete";

#[test]
fn command_dispatch_starts_the_find_files_overlay() {
    let root = temp_root("command");
    let mut app = loaded(&root);
    app.execute_command_text(super::COMMAND).expect("command");

    wait_until(&mut app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == TITLE_PREFIX
                && view.status.ends_with(COMPLETE_SUFFIX)
                && view.lines.len() >= 3
        })
    });
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);
    assert_eq!(app.editor.filename(), "[No Name]");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn paste_updates_the_finder_query() {
    let root = temp_root("paste");
    let mut app = loaded(&root);
    open_finder(&mut app);

    assert!(app.paste_plugin_overlay("beta.txt"));
    wait_filtered(&mut app, "beta.txt", 1);
    assert_eq!(
        app.plugin_overlays.view().expect("view").lines[0].spans[0].text,
        "beta.txt"
    );

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn query_editing_and_navigation_update_filter_and_selection() {
    let root = temp_root("query");
    let mut app = loaded(&root);
    open_finder(&mut app);
    type_text(&mut app, "txt");
    wait_filtered(&mut app, "txt", 3);

    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 2);
    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 2);
    send_key(&mut app, KeyCode::PageUp, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 0);
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 1);
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 2);
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 2);
    send_key(&mut app, KeyCode::Up, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 1);
    send_key(&mut app, KeyCode::Up, KeyModifiers::NONE);
    wait_selection(&mut app, 3, 0);

    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL);
    wait_selection(&mut app, 3, 1);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    wait_selection(&mut app, 3, 0);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    wait_selection(&mut app, 3, 0);
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL);
    wait_selection(&mut app, 3, 1);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
    wait_unfiltered(&mut app);

    type_text(&mut app, "beta");
    wait_filtered(&mut app, "beta", 1);
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    wait_filtered(&mut app, "bet", 1);
    type_text(&mut app, "q");
    wait_filtered(&mut app, "betq", 0);

    let before = (app.editor.filename().to_string(), app.editor.buffer_count());
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    thread::sleep(Duration::from_millis(50));
    app.poll_plugins();
    let view = app
        .plugin_overlays
        .view()
        .expect("no-match accept keeps overlay");
    assert_eq!(view.title, "Find Files: betq");
    assert!(
        view.status.starts_with("0 matches | 0/0 | "),
        "{}",
        view.status
    );
    assert_eq!(
        (app.editor.filename().to_string(), app.editor.buffer_count()),
        before
    );

    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
    wait_unfiltered(&mut app);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn enter_opens_the_selected_workspace_file_and_focuses_editor() {
    let root = temp_root("open");
    let mut app = loaded(&root);
    open_finder(&mut app);
    type_text(&mut app, "beta.txt");
    wait_filtered(&mut app, "beta.txt", 1);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_closed(&mut app);

    assert!(Path::new(app.editor.filename()).ends_with("beta.txt"));
    assert_eq!(app.editor.text_lines(), vec!["second"]);
    assert_eq!(app.editor.buffer_count(), 2);
    assert!(app.is_editor_focused());
    assert_eq!(app.last_message(), None);
    assert_eq!(active_jobs(&app), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn command_ctrl_c_and_focus_loss_close_and_stop_the_session() {
    assert_closes_session("command", |app| press(app, ':'));
    assert_closes_session("ctrl-c", |app| {
        send_key(app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    });
    assert_closes_session("focus-loss", |app| {
        app.clear_focus();
    });
}

fn assert_closes_session(name: &str, trigger: impl FnOnce(&mut crate::app::App)) {
    let root = temp_root(name);
    let mut app = loaded(&root);
    open_finder(&mut app);
    trigger(&mut app);
    wait_closed(&mut app);

    assert_eq!(app.editor.filename(), "[No Name]");
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert_eq!(app.editor.buffer_count(), 1);
    assert_eq!(app.last_message(), None);
    assert_eq!(active_jobs(&app), 0);
    fs::remove_dir_all(root).unwrap();
}

pub(super) fn temp_root(name: &str) -> std::path::PathBuf {
    let root = super::temp_dir(&format!("fuzzy-finder-interaction-{name}"));
    fs::write(root.join("alpha.txt"), "first").unwrap();
    fs::write(root.join("beta.txt"), "second").unwrap();
    fs::write(root.join("gamma.txt"), "third").unwrap();
    root
}

pub(super) fn open_finder(app: &mut crate::app::App) {
    press(app, ' ');
    press(app, 'p');
    press(app, 'f');
    wait_until(app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == TITLE_PREFIX && view.status.ends_with(COMPLETE_SUFFIX)
        })
    });
}

pub(super) fn type_text(app: &mut crate::app::App, text: &str) {
    for key in text.chars() {
        press(app, key);
    }
}

pub(super) fn send_key(app: &mut crate::app::App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers))
        .expect("overlay key");
}

pub(super) fn wait_filtered(app: &mut crate::app::App, query: &str, matches: usize) {
    let title = format!("{TITLE_PREFIX}{query}");
    let status_prefix = format!("{matches} matches | ");
    wait_until(app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == title
                && view.status.starts_with(&status_prefix)
                && view.status.ends_with(COMPLETE_SUFFIX)
                && view.lines.len() == matches
        })
    });
}

fn wait_unfiltered(app: &mut crate::app::App) {
    wait_until(app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == TITLE_PREFIX
                && view.status.ends_with(COMPLETE_SUFFIX)
                && view.selected == Some(0)
                && view.lines.len() >= 3
        })
    });
}

fn wait_selection(app: &mut crate::app::App, matches: usize, selected: usize) {
    let status_prefix = format!("{matches} matches | {}/", selected + 1);
    wait_until(app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.status.starts_with(&status_prefix)
                && view.status.ends_with(COMPLETE_SUFFIX)
                && view.selected == Some(selected)
        })
    });
}

pub(super) fn wait_closed(app: &mut crate::app::App) {
    wait_until(app, |app| {
        app.plugin_overlays.view().is_none()
            && !app.plugins.in_flight.contains(PLUGIN)
            && active_jobs(app) == 0
    });
}

pub(super) fn active_jobs(app: &crate::app::App) -> usize {
    app.plugins
        .host
        .as_ref()
        .expect("plugin host")
        .process_pool()
        .active(PLUGIN)
}
