mod read_only;
mod support;

use std::fs;

use crossterm::event::{KeyCode, KeyModifiers};

use super::interactions::{send_key, temp_root, wait_closed};
use super::loaded;
use support::{answer_input, buffer_text, press_prompt_key, search, wait_marked, wait_prompt};

#[test]
fn ctrl_r_replaces_current_match_without_saving_and_undoes_once() {
    let root = temp_root("replace-current");
    fs::write(root.join("needle.txt"), "one needle here\nsecond\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    answer_input(&mut app, "thread");
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("one thread here\nsecond\n")
    );
    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "one needle here\nsecond\n"
    );
    assert_eq!(
        app.last_message(),
        Some("Replaced 1 match in 1 file: needle.txt")
    );
    assert!(app.editor.is_dirty());
    assert!(app.editor.try_undo());
    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("one needle here\nsecond\n")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn canceled_prompt_closes_the_overlay_without_touching_the_file() {
    let root = temp_root("replace-cancel");
    fs::write(root.join("needle.txt"), "needle\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    wait_prompt(&mut app);
    press_prompt_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_eq!(app.editor.buffer_count(), 1);
    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "needle\n"
    );
    assert_eq!(app.last_message(), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn marks_replace_together_in_one_undo_step() {
    let root = temp_root("replace-marks");
    fs::write(
        root.join("needle.txt"),
        "needle one\nneedle two\nneedle three\n",
    )
    .unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 3);

    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    wait_marked(&mut app, 1);
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    wait_marked(&mut app, 2);
    assert!(app
        .plugin_overlays
        .view()
        .unwrap()
        .lines
        .iter()
        .take(2)
        .all(|line| line.spans[0].text.starts_with("* ")));

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    answer_input(&mut app, "x");
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("x one\nx two\nneedle three\n")
    );
    assert!(app.editor.try_undo());
    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("needle one\nneedle two\nneedle three\n")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn confirmed_replace_all_edits_every_file_without_saving() {
    let root = temp_root("replace-all");
    fs::write(root.join("a.txt"), "needle a\nplain\n").unwrap();
    fs::write(root.join("b.txt"), "needle b\nneedle b two\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 3);

    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    answer_input(&mut app, "hay");
    wait_prompt(&mut app);
    press_prompt_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "a.txt").as_deref(),
        Some("hay a\nplain\n")
    );
    assert_eq!(
        buffer_text(&app, "b.txt").as_deref(),
        Some("hay b\nhay b two\n")
    );
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).unwrap(),
        "needle a\nplain\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("b.txt")).unwrap(),
        "needle b\nneedle b two\n"
    );
    let message = app.last_message().expect("summary");
    assert!(
        message.starts_with("Replaced 3 matches in 2 files: "),
        "{message}"
    );
    assert!(message.contains("a.txt"), "{message}");
    assert!(message.contains("b.txt"), "{message}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn declined_replace_all_changes_nothing() {
    let root = temp_root("replace-all-decline");
    fs::write(root.join("needle.txt"), "needle\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);

    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    answer_input(&mut app, "hay");
    wait_prompt(&mut app);
    press_prompt_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_eq!(app.editor.buffer_count(), 1);
    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "needle\n"
    );
    assert_eq!(app.last_message(), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn changed_disk_text_rejects_stale_target_without_overwriting() {
    let root = temp_root("replace-stale");
    fs::write(root.join("needle.txt"), "needle\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);
    fs::write(root.join("needle.txt"), "changed needle\n").unwrap();

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    answer_input(&mut app, "x");
    wait_closed(&mut app);

    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "changed needle\n"
    );
    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("changed needle\n")
    );
    assert_eq!(
        app.last_message(),
        Some("No matches replaced; 1 file failed: needle.txt (match changed)")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replace_all_reports_partial_failure_after_other_files_change() {
    let root = temp_root("replace-partial");
    fs::write(root.join("a.txt"), "needle a\n").unwrap();
    fs::write(root.join("b.txt"), "needle b\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 2);
    fs::remove_file(root.join("b.txt")).unwrap();

    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    answer_input(&mut app, "hay");
    wait_prompt(&mut app);
    press_prompt_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_eq!(buffer_text(&app, "a.txt").as_deref(), Some("hay a\n"));
    let message = app.last_message().expect("partial summary");
    assert!(
        message.contains("Replaced 1 match in 1 file: a.txt"),
        "{message}"
    );
    assert!(message.contains("1 file failed: b.txt ("), "{message}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replacement_handles_crlf_text_without_changing_disk_bytes() {
    let root = temp_root("replace-crlf");
    fs::write(root.join("needle.txt"), "needle here\r\nsecond\r\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    answer_input(&mut app, "thread");
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("thread here\nsecond\n")
    );
    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "needle here\r\nsecond\r\n"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn empty_replacement_deletes_the_current_match_without_saving() {
    let root = temp_root("replace-empty");
    fs::write(root.join("needle.txt"), "one needle here\n").unwrap();
    let mut app = loaded(&root);
    search(&mut app, "needle", 1);

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    answer_input(&mut app, "");
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "needle.txt").as_deref(),
        Some("one  here\n")
    );
    assert_eq!(
        fs::read_to_string(root.join("needle.txt")).unwrap(),
        "one needle here\n"
    );
    assert_eq!(
        app.last_message(),
        Some("Replaced 1 match in 1 file: needle.txt")
    );
    fs::remove_dir_all(root).unwrap();
}
