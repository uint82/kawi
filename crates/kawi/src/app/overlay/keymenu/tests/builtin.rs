use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_buffer::Buffer;

use super::{app, items, key};
use crate::app::App;
use crate::keymap::Flavor;

fn press(app: &mut App, text: &str) {
    for character in text.chars() {
        app.handle_key(key(KeyCode::Char(character))).unwrap();
    }
}

fn escape() -> KeyEvent {
    KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
}

fn execute(app: &mut App, text: &str) {
    app.run_command(kawi_editor::parse(text).expect("parse"))
        .unwrap();
}

fn open_group(group: char) -> Vec<String> {
    let mut app = app();
    press(&mut app, &format!(" {group}"));
    items(&app)
}

fn lines_app(text: &str) -> App {
    let mut app = App::new(Buffer::from_string(text), Flavor::Vim);
    app.set_screen_size(80, 24);
    app.keyguide_delay = Duration::ZERO;
    app
}

#[test]
fn code_menu_lists_code_tools() {
    assert_eq!(open_group('c'), ["a  code actions", "f  format buffer"]);
}

#[test]
fn diagnostics_menu_lists_diagnostics() {
    assert_eq!(
        open_group('d'),
        [
            "d  show diagnostic at cursor",
            "n  next diagnostic",
            "p  previous diagnostic",
            "l  open diagnostics list",
        ]
    );
}

#[test]
fn explorer_menu_lists_explorer_commands() {
    assert_eq!(
        open_group('e'),
        [
            "e  toggle explorer",
            "f  focus explorer",
            "r  reveal current file",
            "-  open parent directory",
        ]
    );
}

#[test]
fn rename_menu_lists_rename_symbol() {
    assert_eq!(open_group('r'), ["n  rename symbol"]);
}

#[test]
fn symbols_menu_lists_symbols() {
    assert_eq!(
        open_group('s'),
        ["s  document symbols", "w  workspace symbols"]
    );
}

#[test]
fn task_menu_lists_tasks_and_terminal() {
    assert_eq!(
        open_group('t'),
        [
            "c  cancel task",
            "l  list tasks",
            "o  show task output",
            "q  open quickfix list",
            "r  rerun task",
            "t  toggle terminal",
        ]
    );
}

#[test]
fn git_menu_lists_git_actions() {
    assert_eq!(
        open_group('v'),
        [
            "d  show buffer diff",
            "p  preview hunk",
            "s  stage hunk",
            "S  stage buffer",
            "u  unstage hunk",
            "n  next conflict",
            "N  previous conflict",
            "o  take ours",
            "t  take theirs",
            "b  take both",
        ]
    );
}

#[test]
fn visual_code_menu_lists_supported_commands() {
    let mut app = app();
    press(&mut app, "v c");
    assert_eq!(items(&app), ["a  code actions", "f  format buffer"]);
}

#[test]
fn unmapping_leader_mapping_reveals_builtin_command() {
    let mut app = app();
    execute(&mut app, "nmap <leader>ff none");
    press(&mut app, " ff");
    assert!(app.picker.is_none());
    execute(&mut app, "nunmap <leader>ff");
    press(&mut app, " ff");
    assert!(app.picker.is_some());
}

#[test]
fn insert_leader_keys_insert_literal_text() {
    let mut app = app();
    press(&mut app, "i f");
    assert_eq!(app.editor.text_lines(), [" fvalue"]);
    assert!(app.overlay_data().is_none());
}

#[test]
fn native_find_target_key_is_not_leader() {
    let mut app = lines_app("a b\n");
    press(&mut app, "f ");
    assert_eq!(app.editor.cursor_char(), 1);
    assert!(app.overlay_data().is_none());
}

#[test]
fn operator_argument_prefix_shows_hint() {
    let mut app = app();
    press(&mut app, "df");
    let data = app.overlay_data().expect("overlay");
    let menu = data.key_menu.as_ref().expect("key menu");
    assert_eq!(menu.hint, Some("target character"));
    assert!(menu.rows.is_empty());
}

#[test]
fn operator_argument_key_deletes_to_target() {
    let mut app = app();
    press(&mut app, "dfe");
    assert_eq!(app.editor.text_lines(), [""]);
    assert!(app.overlay_data().is_none());
}

#[test]
fn leader_picker_clears_pending_count_before_the_next_motion() {
    let mut app = lines_app("a\nb\nc\nd\n");
    press(&mut app, "3 ff");
    assert!(app.picker.is_some());
    app.handle_key(escape()).unwrap();
    press(&mut app, "dd");
    assert_eq!(app.editor.text_lines(), ["b", "c", "d"]);
}

#[test]
fn leader_picker_clears_pending_register_before_the_next_yank() {
    let mut app = lines_app("alpha\nbeta\n");
    press(&mut app, "\"a ff");
    app.handle_key(escape()).unwrap();
    press(&mut app, "yy");
    press(&mut app, "\"ap");
    assert_eq!(app.editor.text_lines(), ["alpha", "beta"]);
}

#[test]
fn count_is_cleared_when_configured_leader_mapping_runs() {
    let mut app = lines_app("a\nb\nc\nd\n");
    execute(&mut app, "nmap <leader>ff none");
    press(&mut app, "3 ff");
    assert!(app.picker.is_none());
    press(&mut app, "dd");
    assert_eq!(app.editor.text_lines(), ["b", "c", "d"]);
}

#[test]
fn noop_mapping_clears_pending_register_before_the_next_yank() {
    let mut app = lines_app("alpha\nbeta\n");
    execute(&mut app, "nmap <leader>xx none");
    press(&mut app, "\"a xx");
    press(&mut app, "yy");
    press(&mut app, "\"ap");
    assert_eq!(app.editor.text_lines(), ["alpha", "beta"]);
}
