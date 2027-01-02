use std::fs;
use std::path::Path;

use crossterm::event::{KeyCode, KeyModifiers};

use super::interactions::{send_key, temp_root, type_text, wait_closed};
use super::{loaded, press, wait_until};

const TITLE_PREFIX: &str = "Grep: ";
const MATCH_ROW: &str = "notes.txt:2:3:  needle here";

#[test]
fn leader_p_g_greps_workspace_text_and_enter_opens_the_match() {
    let root = temp_root("grep-open");
    fs::write(root.join("notes.txt"), "first\n  needle here\n").unwrap();
    let mut app = loaded(&root);

    press(&mut app, ' ');
    press(&mut app, 'p');
    press(&mut app, 'g');
    wait_until(&mut app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == TITLE_PREFIX && view.status == "0 matches | 0/0 | idle"
        })
    });

    type_text(&mut app, "needle");
    wait_until(&mut app, |app| {
        app.plugin_overlays.view().is_some_and(|view| {
            view.title == "Grep: needle"
                && view.status == "1 matches | 1/1 | complete"
                && view
                    .lines
                    .first()
                    .is_some_and(|line| line.spans[0].text == MATCH_ROW)
        })
    });

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_closed(&mut app);
    assert!(Path::new(app.editor.filename()).ends_with("notes.txt"));
    assert_eq!(app.editor.text_lines(), vec!["first", "  needle here"]);
    assert_eq!((app.editor.row(), app.editor.col()), (1, 2));
    assert!(app.is_editor_focused());
    fs::remove_dir_all(root).unwrap();
}
