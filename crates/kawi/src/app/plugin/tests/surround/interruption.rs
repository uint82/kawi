use std::fs;
use std::time::Instant;

use super::super::common::PLUGIN_INVOCATION_TIMEOUT;
use super::support::*;
use crate::app::App;

const NO_PAIR: &str = "Surround: no matching delimiter pair";

fn finish_sequence(app: &mut App) {
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while app.synthetic.is_active() {
        assert!(Instant::now() < deadline, "synthetic input timed out");
        app.wait_for_redraw().unwrap();
    }
    wait_plugin_idle(app);
}

#[test]
fn failing_command_stops_the_rest_of_a_macro() {
    let root = temp_root("surround-macro-stop");
    let mut app = loaded_with_text(&root, "alpha beta");
    app.editor
        .store_macro_register('a', format!("{}x", delete_chord()));
    let before = snapshot(&app);

    press(&mut app, "@a");
    finish_sequence(&mut app);

    assert!(app
        .last_message()
        .is_some_and(|message| message.contains(NO_PAIR)));
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failing_command_stops_the_rest_of_a_keys_send_sequence() {
    let root = temp_root("surround-keys-send-stop");
    let mut app = loaded_with_text(&root, "alpha beta");
    app.handle_map_command("nmap Q keys.send <leader>udx")
        .unwrap();
    let before = snapshot(&app);

    press(&mut app, "Q");
    finish_sequence(&mut app);

    assert!(app
        .last_message()
        .is_some_and(|message| message.contains(NO_PAIR)));
    assert_eq!(&snapshot(&app), &before);
    fs::remove_dir_all(root).unwrap();
}
