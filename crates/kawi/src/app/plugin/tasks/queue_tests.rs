use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kawi_plugin_task_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn spec(name: &str, script: &str) -> TaskSpec {
    TaskSpec {
        name: name.to_string(),
        command: "sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        cwd: None,
        env: Default::default(),
        parser: kawi_task::ParserSpec::None,
    }
}

fn fill_queue(manager: &mut PluginTaskManager, job: u64, is_full: impl Fn(&PluginTaskJob) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        manager.sync_all();
        let full = manager
            .jobs
            .get("demo")
            .and_then(|jobs| jobs.get(&job))
            .is_some_and(&is_full);
        if full {
            return;
        }
        assert!(Instant::now() < deadline, "task queue did not fill");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[cfg(unix)]
fn queue_stops_accepting_events_at_the_item_limit() {
    let dir = temp_dir("queue-items");
    let (wake, _) = mpsc::channel();
    let mut manager = PluginTaskManager::default();
    let script = r#"i=0; while [ $i -lt 12000 ]; do printf 'line%s\n' "$i"; i=$((i+1)); done"#;
    let started = manager
        .start("demo", &spec("many", script), &dir, wake)
        .unwrap();

    fill_queue(&mut manager, started.job, |entry| {
        entry.events.len() >= MAX_TASK_EVENT_QUEUE_ITEMS
    });

    let entry = &manager.jobs["demo"][&started.job];
    assert_eq!(entry.events.len(), MAX_TASK_EVENT_QUEUE_ITEMS);
    assert!(entry.event_bytes <= MAX_TASK_EVENT_QUEUE_BYTES);
    assert!(entry.pending.is_none());
    assert!(entry.runner.is_some());
    assert_eq!(entry.status.dropped_events, 0);
    manager.stop_plugin("demo");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(unix)]
fn queue_stops_accepting_events_at_the_byte_limit() {
    let dir = temp_dir("queue-bytes");
    let (wake, _) = mpsc::channel();
    let mut manager = PluginTaskManager::default();
    let script = r#"line=$(printf '%4096s' | tr ' ' x); i=0; while [ $i -lt 2100 ]; do printf '%s\n' "$line"; i=$((i+1)); done"#;
    let started = manager
        .start("demo", &spec("wide", script), &dir, wake)
        .unwrap();

    fill_queue(&mut manager, started.job, |entry| {
        entry.pending.as_ref().is_some_and(|event| {
            entry.event_bytes.saturating_add(event.size()) > MAX_TASK_EVENT_QUEUE_BYTES
        })
    });

    let entry = &manager.jobs["demo"][&started.job];
    let pending = entry.pending.as_ref().expect("event held at byte cap");
    assert!(entry.events.len() < MAX_TASK_EVENT_QUEUE_ITEMS);
    assert!(entry.event_bytes <= MAX_TASK_EVENT_QUEUE_BYTES);
    assert!(entry.event_bytes.saturating_add(pending.size()) > MAX_TASK_EVENT_QUEUE_BYTES);
    assert!(entry.runner.is_some());
    assert_eq!(entry.status.dropped_events, 0);
    manager.stop_plugin("demo");
    fs::remove_dir_all(dir).unwrap();
}
