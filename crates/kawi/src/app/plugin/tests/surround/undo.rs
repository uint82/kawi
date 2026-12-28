use std::fs;

use super::support::*;

#[test]
fn one_undo_removes_both_delimiter_edits_and_a_second_undo_stays_at_the_start() {
    let root = temp_root("surround-undo-add");
    let mut app = loaded(&root);
    app.editor.set_cursor_position(0, 2);

    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    assert!(app.editor.try_undo());
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert!(!app.editor.try_undo());
    assert!(app.editor.try_redo());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn one_undo_and_redo_move_both_delimiter_edits_for_change_and_delete() {
    let root = temp_root("surround-undo-change-delete");
    let mut app = loaded_with_text(&root, "(alpha)");
    app.editor.set_cursor_position(0, 2);

    chord(&mut app, &FAMILIES[1].change_chord());
    assert_eq!(app.editor.text_lines(), vec!["[alpha]"]);
    assert!(app.editor.try_undo());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    assert!(app.editor.try_redo());
    assert_eq!(app.editor.text_lines(), vec!["[alpha]"]);

    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert!(app.editor.try_undo());
    assert_eq!(app.editor.text_lines(), vec!["[alpha]"]);
    assert!(app.editor.try_redo());
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    fs::remove_dir_all(root).unwrap();
}
