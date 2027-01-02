use std::fs;

use crossterm::event::{KeyCode, KeyModifiers};

use super::super::interactions::{send_key, temp_root, wait_closed};
use super::super::loaded;
use super::support::{
    answer_input, buffer_text, last_notice, press_prompt_key, restrict_buffer_writes, search,
    wait_prompt,
};

#[test]
fn replace_all_reports_a_read_only_path_failure() {
    let root = temp_root("replace-read-only");
    fs::write(root.join("allowed.txt"), "needle allowed\n").unwrap();
    fs::write(root.join("read-only.txt"), "needle read-only\n").unwrap();
    let mut app = loaded(&root);
    restrict_buffer_writes(&mut app, "allowed.txt");
    search(&mut app, "needle", 2);

    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    answer_input(&mut app, "hay");
    wait_prompt(&mut app);
    press_prompt_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    wait_closed(&mut app);

    assert_eq!(
        buffer_text(&app, "allowed.txt").as_deref(),
        Some("hay allowed\n")
    );
    assert_eq!(buffer_text(&app, "read-only.txt"), None);
    assert_eq!(
        fs::read_to_string(root.join("read-only.txt")).unwrap(),
        "needle read-only\n"
    );
    assert_eq!(
        last_notice(&app),
        "Replaced 1 match in 1 file: allowed.txt; 1 file failed: read-only.txt (open failed: capability denied: editor.buffers.write)"
    );
    fs::remove_dir_all(root).unwrap();
}
