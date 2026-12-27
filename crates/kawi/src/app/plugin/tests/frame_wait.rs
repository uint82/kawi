use std::sync::mpsc;
use std::time::Instant;

use kawi_plugin::PluginHostEvent;

use super::common::app;

#[test]
fn frame_wait_services_queued_plugin_events() {
    let mut app = app();
    let (sender, receiver) = mpsc::channel();
    sender
        .send(PluginHostEvent::Log {
            plugin: "wake".to_string(),
            line: "queued before wait".to_string(),
        })
        .unwrap();
    drop(sender);
    app.plugins.events = Some(receiver);
    app.last_frame = Instant::now();
    app.wait_for_frame_budget().unwrap();
    assert_eq!(app.plugins.logs("wake"), vec!["queued before wait"]);
}
