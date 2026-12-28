use std::time::Duration;

use kawi_plugin::{PluginError, PluginHostEvent};

use super::support::{
    deny_editor_write, finish, lines, ordering_app, press, run_macro, PluginOptions, DELAY, FAIL,
    PLUGIN, WRAP,
};

fn assert_stopped(app: &crate::app::App) {
    assert!(!app.synthetic.is_active());
    assert_eq!(lines(app), ["alpha"]);
}

#[test]
fn guest_error_stops_a_macro_before_the_next_key() {
    let (_root, mut app) = ordering_app("macro-guest-error", "alpha", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{FAIL}x"));
    finish(&mut app);
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("wrap failed")));
}

#[test]
fn guest_error_stops_keys_send_before_the_next_key() {
    let (_root, mut app) = ordering_app("send-guest-error", "alpha", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>ufx")
        .unwrap();
    press(&mut app, "Q");
    finish(&mut app);
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("wrap failed")));
}

#[test]
fn queue_full_stops_a_macro_before_the_next_key() {
    let (_root, mut app) = ordering_app("queue-full", "alpha", PluginOptions::default());
    press(&mut app, DELAY);
    for _ in 0..4 {
        press(&mut app, DELAY);
    }
    assert_eq!(app.plugins.queue_depth(PLUGIN), 4);
    run_macro(&mut app, 'a', &format!("{DELAY}x"));
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("plugin queue is full")));
    finish(&mut app);
}

#[test]
fn denied_write_capability_stops_a_macro_before_the_next_key() {
    let (_root, mut app) = ordering_app("denied-write", "alpha", PluginOptions::default());
    deny_editor_write(&mut app);
    run_macro(&mut app, 'a', &format!("{WRAP}x"));
    finish(&mut app);
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("editor.write")));
}

#[test]
fn queue_expiry_stops_a_synthetic_sequence_before_the_next_key() {
    let (_root, mut app) = ordering_app("queue-expiry", "alpha", PluginOptions::default());
    press(&mut app, DELAY);
    app.plugins.queue_wait_override = Some(Duration::from_millis(20));
    run_macro(&mut app, 'a', &format!("{WRAP}x"));
    finish(&mut app);
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("queue wait exceeded")));
}

#[test]
fn transport_failure_stops_a_synthetic_sequence_before_the_next_key() {
    let (_root, mut app) = ordering_app("transport-failure", "alpha", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{DELAY}x"));
    let request = *app.plugins.tracked.keys().next().expect("tracked request");
    app.handle_plugin_event(PluginHostEvent::InvocationFinished {
        plugin: PLUGIN.to_string(),
        request,
        result: Err(PluginError::WorkerStopped),
    });
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("plugin worker stopped")));
    app.plugins.stop_plugin(PLUGIN);
}

#[test]
fn plugin_stop_stops_a_synthetic_sequence_before_the_next_key() {
    let (_root, mut app) = ordering_app("plugin-stop", "alpha", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{DELAY}x"));
    app.plugins.stop_plugin(PLUGIN);
    app.poll_plugins();
    assert_stopped(&app);
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("plugin stopped")));
}
