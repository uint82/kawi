use std::fs;

use kawi_editor::Mode;

use super::support::*;

#[test]
fn normal_add_chords_cycle_all_families_and_delete_removes_the_inner_pair() {
    let root = temp_root("surround-normal-adds");
    let mut app = loaded(&root);
    app.editor.set_cursor_position(0, 2);

    for (index, family) in FAMILIES.iter().enumerate() {
        chord(&mut app, &family.add_chord());
        assert_eq!(
            app.editor.text_lines(),
            vec![nest(&FAMILIES[..=index], "alpha")]
        );
        assert_eq!(app.cursor_position(), (0, index + 3));
        assert_eq!(app.editor_selection(), None);
    }
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec![nest(&FAMILIES[..6], "alpha")]);
    assert_eq!(app.cursor_position(), (0, 8));
    assert_eq!(app.editor_mode(), Mode::Normal);
    assert_eq!(app.editor_selection(), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn normal_change_chords_change_to_every_family() {
    for (index, family) in FAMILIES.iter().enumerate() {
        let root = temp_root(&format!("surround-normal-change-{index}"));
        let source = if family.token() == "(" {
            "[alpha]"
        } else {
            "(alpha)"
        };
        let mut app = loaded_with_text(&root, source);
        app.editor.set_cursor_position(0, 3);

        chord(&mut app, &family.change_chord());

        assert_eq!(
            app.editor.text_lines(),
            vec![format!("{}alpha{}", family.token(), family.close())]
        );
        assert_eq!(app.cursor_position(), (0, 3));
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn normal_add_change_and_delete_keep_the_cursor_on_the_original_character() {
    let root = temp_root("surround-normal-cursor");
    let mut app = loaded(&root);
    app.editor.set_cursor_position(0, 2);

    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    assert_eq!(app.cursor_position(), (0, 3));
    chord(&mut app, &FAMILIES[1].change_chord());
    assert_eq!(app.editor.text_lines(), vec!["[alpha]"]);
    assert_eq!(app.cursor_position(), (0, 3));
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha"]);
    assert_eq!(app.cursor_position(), (0, 2));
    assert_eq!(app.editor_mode(), Mode::Normal);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_on_each_delimiter_follows_restoration_rules() {
    let cases = [
        ("(alpha)", (0, 0), "alpha", (0, 0)),
        ("(alpha)", (0, 6), "alpha", (0, 4)),
        ("()", (0, 0), "", (0, 0)),
        ("()", (0, 1), "", (0, 0)),
    ];
    for (index, (text, cursor, expected_text, expected_cursor)) in cases.into_iter().enumerate() {
        let root = temp_root(&format!("surround-delete-cursor-{index}"));
        let mut app = loaded_with_text(&root, text);
        app.editor.set_cursor_position(cursor.0, cursor.1);

        chord(&mut app, delete_chord());

        assert_eq!(app.editor.text_lines(), vec![expected_text]);
        assert_eq!(app.cursor_position(), expected_cursor);
        assert_eq!(app.editor_selection(), None);
        fs::remove_dir_all(root).unwrap();
    }
}
