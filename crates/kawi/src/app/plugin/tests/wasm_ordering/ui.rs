use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use super::support::{
    lines, ordering_app, press, push, push_buffered_input, run_macro, wait_for_plugin_idle,
    wait_for_synthetic_end, PluginOptions, CONFIRM,
};

#[test]
fn plugin_prompt_handoff_pauses_the_sequence_and_discards_buffered_input() {
    let (_root, mut app) = ordering_app("prompt-handoff", "alpha beta", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{CONFIRM}x"));
    push_buffered_input(&mut app, 8);
    push(&mut app, Event::Key(super::support::key('y')));
    wait_for_synthetic_end(&mut app);
    assert!(app.plugin_ui.has_prompt());
    assert!(app.plugins.is_in_flight(super::support::PLUGIN));
    assert_eq!(app.last_message(), Some("Macro stopped: plugin UI opened"));
    assert_eq!(lines(&app), ["alpha beta"]);
    assert_eq!(app.cursor_position(), (0, 0));
    push(&mut app, Event::Key(super::support::key('y')));
    app.wait_for_redraw().unwrap();
    wait_for_plugin_idle(&mut app);
    assert_eq!(app.last_message(), Some("confirmed"));
    assert_eq!(lines(&app), ["alpha beta"]);
    assert_eq!(app.cursor_position(), (0, 0));
}

#[test]
fn focused_overlay_handoff_reports_keys_send_and_leaves_the_overlay_open() {
    let (_root, mut app) = ordering_app("overlay-handoff", "alpha beta", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>uox")
        .unwrap();
    press(&mut app, "Q");
    push_buffered_input(&mut app, 8);
    wait_for_synthetic_end(&mut app);
    assert!(app.plugin_ui.has_foreground());
    assert_eq!(
        app.last_message(),
        Some("keys.send stopped: plugin UI opened")
    );
    assert_eq!(lines(&app), ["alpha beta"]);
    assert_eq!(app.cursor_position(), (0, 0));
    push(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
    );
    app.wait_for_redraw().unwrap();
    wait_for_plugin_idle(&mut app);
    assert_eq!(app.last_message(), Some("overlay key:j"));
    assert!(app.plugin_overlays.view().is_some());
    assert_eq!(lines(&app), ["alpha beta"]);
}

#[test]
fn prompt_handoff_after_keys_send_reports_the_send_source() {
    let (_root, mut app) = ordering_app("send-prompt-handoff", "alpha", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>uc x")
        .unwrap();
    press(&mut app, "Q");
    wait_for_synthetic_end(&mut app);
    assert_eq!(
        app.last_message(),
        Some("keys.send stopped: plugin UI opened")
    );
    assert!(app.plugin_ui.has_prompt());
    push(&mut app, Event::Key(super::support::key('n')));
    app.wait_for_redraw().unwrap();
    wait_for_plugin_idle(&mut app);
    assert_eq!(app.last_message(), Some("canceled"));
}
