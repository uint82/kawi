use std::fs;

use kawi_editor::Mode;

use super::support::*;
use crate::app::App;

const NO_WORD: &str = "Surround: no word under cursor";
const EMPTY_SELECTION: &str = "Surround: no content selected";
const NO_PAIR: &str = "Surround: no matching delimiter pair";
const SAME_FAMILY: &str = "Surround: pair already uses that delimiter";
const UNSUPPORTED_MODE: &str = "Surround: unsupported mode";

fn assert_command_rejected(
    name: &str,
    text: &str,
    command: &str,
    message: &str,
    setup: impl FnOnce(&mut App),
) {
    let root = temp_root(name);
    let mut app = loaded_with_text(&root, text);
    setup(&mut app);
    let before = snapshot(&app);
    assert_rejected(&mut app, &before, command, message);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_word_or_pair_rejection_leaves_state_unchanged() {
    assert_command_rejected(
        "surround-missing-word",
        " - ",
        "surround.add-parens",
        NO_WORD,
        |app| {
            assert!(app.editor.set_cursor_position(0, 1));
        },
    );
    assert_command_rejected(
        "surround-missing-pair",
        "alpha",
        "surround.delete",
        NO_PAIR,
        |app| {
            assert!(app.editor.set_cursor_position(0, 2));
        },
    );
}

#[test]
fn same_family_change_rejection_leaves_state_unchanged() {
    assert_command_rejected(
        "surround-same-family",
        "(alpha)",
        "surround.change-parens",
        SAME_FAMILY,
        |app| {
            assert!(app.editor.set_cursor_position(0, 2));
        },
    );
}

#[test]
fn unsupported_mode_rejection_leaves_state_unchanged() {
    assert_command_rejected(
        "surround-unsupported-mode",
        "alpha",
        "surround.add-parens",
        UNSUPPORTED_MODE,
        |app| {
            assert!(app.editor.set_cursor_position(0, 2));
            assert!(app.editor.set_editor_mode(Mode::Insert));
        },
    );
}

#[test]
fn empty_and_mismatched_visual_selections_leave_state_unchanged() {
    assert_command_rejected(
        "surround-empty-selection",
        "",
        "surround.add-parens",
        EMPTY_SELECTION,
        |app| {
            assert!(app.editor.set_selection_ends((0, 0), (0, 0)));
        },
    );
    assert_command_rejected(
        "surround-mismatched-pair",
        "(alpha]",
        "surround.delete",
        NO_PAIR,
        |app| {
            assert!(app.editor.set_selection_ends((0, 1), (0, 5)));
        },
    );
}

#[test]
fn fixed_command_with_a_trailing_argument_leaves_state_unchanged() {
    let root = temp_root("surround-trailing-argument");
    let mut app = loaded(&root);
    app.editor.set_cursor_position(0, 2);
    let before = snapshot(&app);

    let reported = command_failure(&mut app, "surround.add-parens (");

    assert!(
        reported.contains("Surround: unexpected argument"),
        "{reported}"
    );
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}
