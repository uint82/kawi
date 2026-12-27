use std::fs;
use std::path::Path;

use crossterm::event::{KeyCode, KeyModifiers};

use super::interactions::{send_key, temp_root, type_text, wait_closed, wait_filtered};
use super::{loaded, wait_until};

#[cfg(unix)]
const SPECIAL_NAME: &str = "weird \"q\"\\b\n\r\tt\x1b.txt";
#[cfg(unix)]
const SPECIAL_DISPLAY: &str = r#"weird "q"\\b\x0A\x0D\x09t\x1B.txt"#;

#[cfg(unix)]
#[test]
fn special_filename_displays_escaped_and_opens_its_stored_path() {
    let root = temp_root("special-name");
    let path = root.join(SPECIAL_NAME);
    fs::write(&path, "escaped").unwrap();
    let mut app = loaded(&root);

    open_filtered(&mut app, "weird", SPECIAL_DISPLAY);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_same_file(app.editor.filename(), &path);
    assert_eq!(app.editor.text_lines(), vec!["escaped"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn long_escaped_path_is_clipped_and_still_opens_the_stored_path() {
    let root = temp_root("long-path");
    let components = vec!["a".repeat(240); 5];
    let relative = format!("{}/needle.txt", components.join("/"));
    let path = root.join(&relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "deep").unwrap();
    let expected = format!("{}...", &relative[..997]);
    let mut app = loaded(&root);

    open_filtered(&mut app, "needle", &expected);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_same_file(app.editor.filename(), &path);
    assert_eq!(app.editor.text_lines(), vec!["deep"]);
    fs::remove_dir_all(root).unwrap();
}

fn open_filtered(app: &mut crate::app::App, query: &str, row: &str) {
    super::interactions::open_finder(app);
    type_text(app, query);
    wait_filtered(app, query, 1);
    wait_until(app, |app| {
        app.plugin_overlays
            .view()
            .is_some_and(|view| view.lines[0].spans[0].text == row)
    });
}

fn assert_same_file(actual: &str, expected: &Path) {
    assert_eq!(
        fs::canonicalize(Path::new(actual)).unwrap(),
        fs::canonicalize(expected).unwrap()
    );
}
