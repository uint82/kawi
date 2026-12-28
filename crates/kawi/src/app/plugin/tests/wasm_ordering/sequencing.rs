use std::time::Duration;

use super::support::{
    finish, key, lines, ordering_app, press, run_macro, PluginOptions, DELAY, NOTICE, WRAP,
};

#[test]
fn built_in_macro_keys_finish_without_yielding() {
    let (_root, mut app) = ordering_app("builtin-batch", "abc", PluginOptions::default());
    run_macro(&mut app, 'a', "llx");
    assert!(!app.synthetic.is_active());
    assert_eq!(lines(&app), ["ab"]);
}

#[test]
fn nested_macro_motion_waits_for_the_inner_wrap() {
    let (_root, mut app) = ordering_app("nested-macro", "alpha beta", PluginOptions::default());
    app.editor.store_macro_register('b', WRAP.to_string());
    run_macro(&mut app, 'a', "@bw");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn counted_macro_waits_for_each_wrap() {
    let (_root, mut app) = ordering_app(
        "counted-macro",
        "alpha beta gamma",
        PluginOptions::default(),
    );
    app.editor.store_macro_register('a', format!("{WRAP}2w"));
    press(&mut app, "2@a");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) (beta) gamma"]);
}

#[test]
fn quit_from_a_macro_stops_the_remaining_keys() {
    let (_root, mut app) = ordering_app("quit-macro", "abc", PluginOptions::default());
    app.handle_map_command("nmap Q file.quit").unwrap();
    run_macro(&mut app, 'a', "Qx");
    assert!(!app.synthetic.is_active());
    assert_eq!(lines(&app), ["abc"]);
}

#[test]
fn noninteractive_notice_does_not_take_control() {
    let (_root, mut app) = ordering_app("notice-macro", "alpha beta", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{NOTICE}w"));
    finish(&mut app);
    assert_eq!(app.cursor_position(), (0, 6));
    assert!(app
        .last_message()
        .is_some_and(|message| message.contains("notice")));
}

#[test]
fn mapping_timeout_waits_for_the_barrier_and_resets_after_completion() {
    let (_root, mut app) = ordering_app("mapping-timeout", "abc", PluginOptions::default());
    app.keymaps.set_timeout(Duration::from_millis(20));
    app.handle_map_command("nmap gg file.save").unwrap();
    run_macro(&mut app, 'a', DELAY);
    app.advance_synthetic_input().unwrap();
    app.handle_key(key('g')).unwrap();
    assert_eq!(app.keymaps.pending_text().as_deref(), Some("g"));
    std::thread::sleep(Duration::from_millis(30));
    assert!(app.mapping_wait_timeout().is_none());
    assert!(app.flush_mapping_timeout().unwrap().is_none());
    assert_eq!(app.keymaps.pending_text().as_deref(), Some("g"));
    finish(&mut app);
    assert!(app.keymaps.pending_text().is_none());
}
