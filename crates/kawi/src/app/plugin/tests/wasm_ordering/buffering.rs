use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::support::{
    finish, key, lines, ordering_app, push, push_buffered_input, run_macro, PluginOptions, FAIL,
    LONG, PLUGIN,
};

fn interrupt() -> Event {
    Event::Key(KeyEvent::new_with_kind(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL,
        KeyEventKind::Press,
    ))
}

#[test]
fn buffered_key_paste_and_mouse_wait_for_the_plugin_in_order() {
    let (_root, mut app) = ordering_app("buffered-order", "abc", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{LONG}x"));
    push_buffered_input(&mut app, 5);
    finish(&mut app);
    assert_eq!(lines(&app), ["bcX"]);
    assert_eq!(app.cursor_position(), (0, 0));
}

#[test]
fn interrupt_cancels_the_macro_but_keeps_the_accepted_command() {
    let (_root, mut app) = ordering_app("interrupt", "abc", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{LONG}x"));
    push_buffered_input(&mut app, 5);
    push(&mut app, interrupt());
    push(&mut app, Event::Key(key('x')));
    app.wait_for_redraw().unwrap();
    assert!(!app.synthetic.is_active());
    assert!(app.plugins.is_in_flight(PLUGIN));
    assert_eq!(lines(&app), ["bXc"]);
    assert_eq!(app.cursor_position(), (0, 0));
    finish(&mut app);
    assert_eq!(lines(&app), ["bXc"]);
}

#[test]
fn resize_is_immediate_and_buffered_input_keeps_its_order() {
    let (_root, mut app) = ordering_app("resize-buffer", "abc", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{LONG}x"));
    push(&mut app, Event::Resize(100, 30));
    push_buffered_input(&mut app, 5);
    app.wait_for_redraw().unwrap();
    assert_eq!(app.screen_width, 100);
    assert!(app.synthetic.is_active());
    assert_eq!(lines(&app), ["abc"]);
    finish(&mut app);
    assert_eq!(lines(&app), ["bcX"]);
    assert_eq!(app.cursor_position(), (0, 0));
}

#[test]
fn buffered_input_survives_a_failed_command() {
    let (_root, mut app) = ordering_app("failure-buffer", "abc", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{}x", FAIL));
    push_buffered_input(&mut app, 5);
    finish(&mut app);
    assert_eq!(lines(&app), ["abXc"]);
    assert_eq!(app.cursor_position(), (0, 0));
}
