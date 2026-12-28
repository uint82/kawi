use std::collections::BTreeSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kawi_plugin::PluginHostEvent;

use super::common::app;
use crate::app::{KeyPluginWait, FRAME_INTERVAL};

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

#[test]
fn only_key_input_tracks_plugin_wait() {
    let mut app = app();
    app.plugins.in_flight.insert("wake".to_string());
    app.track_key_plugin_wait("wake");
    assert!(app.key_plugin_wait.is_none());
    app.key_input = true;
    app.track_key_plugin_wait("wake");
    let wait = app.key_plugin_wait.as_ref().expect("wait");
    assert!(wait.plugins.contains("wake"));
}

#[test]
fn key_plugin_wait_ends_when_the_invocation_finishes() {
    let mut app = app();
    app.plugins.in_flight.insert("wake".to_string());
    let (sender, receiver) = mpsc::channel();
    app.plugins.events = Some(receiver);
    let started = Instant::now();
    app.key_plugin_wait = Some(KeyPluginWait {
        plugins: BTreeSet::from(["wake".to_string()]),
        deadline: started + Duration::from_secs(1),
    });
    let wake = app.events.wake();
    let sender_thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(5));
        sender
            .send(PluginHostEvent::InvocationFinished {
                plugin: "wake".to_string(),
                request: 0,
                result: Ok(serde_json::Value::Null),
            })
            .unwrap();
        let _ = wake.send(());
    });
    assert!(!app.wait_for_key_plugin_command().unwrap());
    assert!(!app.plugins.is_in_flight("wake"));
    assert!(app.key_plugin_wait.is_none());
    assert!(started.elapsed() >= Duration::from_millis(5));
    sender_thread.join().unwrap();
}

#[test]
fn key_plugin_wait_stops_at_the_frame_deadline() {
    let mut app = app();
    app.plugins.in_flight.insert("busy".to_string());
    let started = Instant::now();
    app.key_plugin_wait = Some(KeyPluginWait {
        plugins: BTreeSet::from(["busy".to_string()]),
        deadline: started + FRAME_INTERVAL,
    });
    assert!(!app.wait_for_key_plugin_command().unwrap());
    assert!(started.elapsed() >= FRAME_INTERVAL);
    assert!(app.key_plugin_wait.is_none());
    assert!(app.plugins.is_in_flight("busy"));
}
