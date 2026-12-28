use std::fs;

use super::support::*;

#[test]
fn generic_command_line_accepts_open_and_close_tokens() {
    let root = temp_root("surround-command-line");
    let mut app = loaded(&root);
    app.editor.set_cursor_position(0, 2);

    command(&mut app, "surround.add (");
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    assert_eq!(app.cursor_position(), (0, 3));
    command(&mut app, "surround.add ]");
    assert_eq!(app.editor.text_lines(), vec!["([alpha])"]);
    assert_eq!(app.cursor_position(), (0, 4));
    command(&mut app, "surround.change }");
    assert_eq!(app.editor.text_lines(), vec!["({alpha})"]);
    assert_eq!(app.cursor_position(), (0, 4));
    command(&mut app, "surround.change [");
    assert_eq!(app.editor.text_lines(), vec!["([alpha])"]);
    assert_eq!(app.cursor_position(), (0, 4));
    fs::remove_dir_all(root).unwrap();
}
