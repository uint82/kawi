use std::fs;

use kawi_editor::Mode;

use super::support::*;

#[test]
fn visual_add_chords_cycle_all_families_and_delete_removes_the_inner_pair() {
    let root = temp_root("surround-visual-adds");
    let mut app = loaded(&root);
    app.editor.set_selection_ends((0, 0), (0, 5));

    for (index, family) in FAMILIES.iter().enumerate() {
        chord(&mut app, &family.add_chord());
        assert_eq!(
            app.editor.text_lines(),
            vec![nest(&FAMILIES[..=index], "alpha")]
        );
        let offset = index + 1;
        assert_eq!(app.editor_selection(), Some(((0, offset), (0, 4 + offset))));
        assert_eq!(app.cursor_position(), (0, 4 + offset));
    }
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec![nest(&FAMILIES[..6], "alpha")]);
    assert_eq!(app.editor_selection(), Some(((0, 6), (0, 10))));
    assert_eq!(app.cursor_position(), (0, 10));
    assert_eq!(app.editor_mode(), Mode::Visual);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn visual_change_chords_change_to_every_family() {
    for (index, family) in FAMILIES.iter().enumerate() {
        let root = temp_root(&format!("surround-visual-change-{index}"));
        let source = if family.token() == "(" {
            "[alpha]"
        } else {
            "(alpha)"
        };
        let mut app = loaded_with_text(&root, source);
        app.editor.set_selection_ends((0, 1), (0, 5));

        chord(&mut app, &family.change_chord());

        assert_eq!(
            app.editor.text_lines(),
            vec![format!("{}alpha{}", family.token(), family.close())]
        );
        assert_eq!(app.editor_selection(), Some(((0, 1), (0, 5))));
        assert_eq!(app.cursor_position(), (0, 5));
        assert_eq!(app.editor_mode(), Mode::Visual);
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn forward_visual_operations_preserve_selection_and_direction() {
    let root = temp_root("surround-visual-forward");
    let mut app = loaded_with_text(&root, "alpha beta");
    app.editor.set_selection_ends((0, 6), (0, 9));

    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha (beta)"]);
    assert_eq!(app.editor_selection(), Some(((0, 7), (0, 10))));
    assert_eq!(app.cursor_position(), (0, 10));
    chord(&mut app, &FAMILIES[1].change_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha [beta]"]);
    assert_eq!(app.editor_selection(), Some(((0, 7), (0, 10))));
    assert_eq!(app.cursor_position(), (0, 10));
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha beta"]);
    assert_eq!(app.editor_selection(), Some(((0, 6), (0, 9))));
    assert_eq!(app.cursor_position(), (0, 9));
    assert_eq!(app.editor_mode(), Mode::Visual);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reverse_visual_operations_preserve_selection_and_direction() {
    let root = temp_root("surround-visual-reverse");
    let mut app = loaded_with_text(&root, "alpha beta");
    app.editor.set_selection_ends((0, 9), (0, 6));

    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha (beta)"]);
    assert_eq!(app.editor_selection(), Some(((0, 7), (0, 10))));
    assert_eq!(app.cursor_position(), (0, 7));
    chord(&mut app, &FAMILIES[1].change_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha [beta]"]);
    assert_eq!(app.editor_selection(), Some(((0, 7), (0, 10))));
    assert_eq!(app.cursor_position(), (0, 7));
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha beta"]);
    assert_eq!(app.editor_selection(), Some(((0, 6), (0, 9))));
    assert_eq!(app.cursor_position(), (0, 6));
    assert_eq!(app.editor_mode(), Mode::Visual);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn multiline_selection_edits_at_line_end_boundaries() {
    let root = temp_root("surround-visual-multiline");
    let mut app = loaded_with_text(&root, "alpha\nbeta\ngamma");
    app.editor.set_selection_ends((0, 2), (1, 4));

    chord(&mut app, &FAMILIES[0].add_chord());
    assert_eq!(app.editor.text_lines(), vec!["al(pha", "beta)", "gamma"]);
    assert_eq!(app.editor_selection(), Some(((0, 3), (1, 3))));
    assert_eq!(app.cursor_position(), (1, 3));
    chord(&mut app, &FAMILIES[1].change_chord());
    assert_eq!(app.editor.text_lines(), vec!["al[pha", "beta]", "gamma"]);
    assert_eq!(app.editor_selection(), Some(((0, 3), (1, 3))));
    assert_eq!(app.cursor_position(), (1, 3));
    chord(&mut app, delete_chord());
    assert_eq!(app.editor.text_lines(), vec!["alpha", "beta", "gamma"]);
    assert_eq!(app.editor_selection(), Some(((0, 2), (1, 3))));
    assert_eq!(app.cursor_position(), (1, 3));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn visual_line_input_restores_as_an_ordinary_visual_range() {
    let root = temp_root("surround-visual-line");
    let mut app = loaded_with_text(&root, "alpha\nbeta\ngamma");
    app.editor.set_selection_ends((0, 0), (1, 0));
    assert!(app.editor.set_editor_mode(Mode::VisualLine));
    assert_eq!(app.editor_selection(), Some(((0, 0), (1, 4))));

    chord(&mut app, &FAMILIES[0].add_chord());

    assert_eq!(app.editor.text_lines(), vec!["(alpha", "beta)", "gamma"]);
    assert_eq!(app.editor_mode(), Mode::Visual);
    assert_eq!(app.editor_selection(), Some(((0, 1), (1, 3))));
    assert_eq!(app.cursor_position(), (1, 3));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn visual_block_input_restores_with_linear_semantics() {
    let root = temp_root("surround-visual-block");
    let mut app = loaded_with_text(&root, "abcd\nefgh");
    app.editor.set_selection_ends((0, 1), (1, 2));
    assert!(app.editor.set_editor_mode(Mode::VisualBlock));
    assert_eq!(app.editor_selection(), Some(((0, 1), (1, 2))));

    chord(&mut app, &FAMILIES[0].add_chord());

    assert_eq!(app.editor.text_lines(), vec!["a(bcd", "efg)h"]);
    assert_eq!(app.editor_mode(), Mode::Visual);
    assert_eq!(app.editor_selection(), Some(((0, 2), (1, 2))));
    assert_eq!(app.cursor_position(), (1, 2));
    fs::remove_dir_all(root).unwrap();
}
