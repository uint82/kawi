use super::support::{
    finish, lines, ordering_app, press, run_macro, PluginOptions, DELAY, LONG, PLUGIN, SLOW_WRAP,
    TIMER, WRAP,
};

#[test]
fn macro_motion_waits_for_the_wrap_command() {
    let (_root, mut app) = ordering_app("macro-wrap", "alpha beta", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{WRAP}w"));
    assert!(app.synthetic.is_active());
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn keys_send_motion_waits_for_the_wrap_command() {
    let (_root, mut app) = ordering_app("send-wrap", "alpha beta", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>u(w")
        .unwrap();
    press(&mut app, "Q");
    assert!(app.synthetic.is_active());
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn slow_wrap_finishes_before_the_motion() {
    let (_root, mut app) = ordering_app("slow-wrap", "alpha beta", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{SLOW_WRAP}w"));
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn queued_wrap_finishes_before_the_motion() {
    let (_root, mut app) = ordering_app("queued-wrap", "alpha beta", PluginOptions::default());
    press(&mut app, DELAY);
    run_macro(&mut app, 'a', &format!("{WRAP}w"));
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn coalesced_wrap_runs_once_before_the_motion() {
    let (_root, mut app) = ordering_app("coalesced-wrap", "alpha beta", PluginOptions::default());
    press(&mut app, LONG);
    press(&mut app, WRAP);
    press(&mut app, WRAP);
    run_macro(&mut app, 'a', &format!("{WRAP}w"));
    assert!(app.synthetic.is_active());
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
    assert_eq!(app.plugins.queue_counters(PLUGIN).queued, 1);
}

#[test]
fn delay_in_a_macro_holds_the_next_key() {
    let (_root, mut app) = ordering_app("delay-macro", "alpha beta", PluginOptions::default());
    run_macro(&mut app, 'a', &format!("{DELAY}x"));
    assert_eq!(lines(&app), ["alpha beta"]);
    finish(&mut app);
    assert_eq!(lines(&app), ["lpha beta"]);
}

#[test]
fn slow_wrap_in_keys_send_finishes_before_the_motion() {
    let (_root, mut app) = ordering_app("send-slow-wrap", "alpha beta", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>u)w")
        .unwrap();
    press(&mut app, "Q");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn nested_keys_send_waits_for_the_inner_wrap() {
    let (_root, mut app) = ordering_app("send-nested-send", "alpha beta", PluginOptions::default());
    app.handle_map_command("nmap S keys.send <leader>u(")
        .unwrap();
    app.handle_map_command("nmap Q keys.send Sw").unwrap();
    press(&mut app, "Q");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn macro_waits_for_wrap_sent_by_keys_send() {
    let (_root, mut app) = ordering_app("macro-send-wrap", "alpha beta", PluginOptions::default());
    app.handle_map_command("nmap Q keys.send <leader>u(")
        .unwrap();
    run_macro(&mut app, 'a', "Qw");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn keys_send_waits_for_a_macro_wrap() {
    let (_root, mut app) = ordering_app("send-macro-wrap", "alpha beta", PluginOptions::default());
    app.editor.store_macro_register('b', WRAP.to_string());
    app.handle_map_command("nmap Q keys.send @bw").unwrap();
    press(&mut app, "Q");
    finish(&mut app);
    assert_eq!(lines(&app), ["(alpha) beta"]);
}

#[test]
fn scheduled_timer_does_not_hold_the_barrier() {
    let (_root, mut app) = ordering_app("timer-barrier", "alpha beta", PluginOptions::default());
    let started = std::time::Instant::now();
    run_macro(&mut app, 'a', &format!("{TIMER}{WRAP}w"));
    finish(&mut app);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(lines(&app), ["(alpha) beta"]);
    assert_eq!(app.plugins.registered_timers(PLUGIN).len(), 1);
}
