use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::super::events::JobEventQueue;
use crate::memory::PluginMemory;
use crate::protocol::{
    JobExitedEvent, JobOutputEvent, JobState, JobStream, ProcessJobEvent,
    MAX_JOB_EVENT_QUEUE_BYTES, MAX_JOB_EVENT_QUEUE_ITEMS,
};

fn output(data: impl Into<String>) -> ProcessJobEvent {
    ProcessJobEvent::Output(JobOutputEvent {
        job: 1,
        stream: JobStream::Stdout,
        data: data.into(),
        truncated: false,
    })
}

fn exited() -> ProcessJobEvent {
    ProcessJobEvent::Exited(JobExitedEvent {
        job: 1,
        state: JobState::Exited,
        exit_code: Some(0),
        signal: None,
    })
}

#[test]
fn drains_events_in_order() {
    let queue = JobEventQueue::new(PluginMemory::new());
    assert!(queue.push(output("first")));
    assert!(queue.push(output("second")));
    assert!(queue.push(exited()));
    let events = queue.drain(usize::MAX);
    assert_eq!(events.len(), 3);
    assert_eq!(events[0], output("first"));
    assert_eq!(events[1], output("second"));
    assert_eq!(events[2], exited());
    assert!(queue.drain(usize::MAX).is_empty());
}

#[test]
fn drain_respects_the_batch_limit() {
    let queue = JobEventQueue::new(PluginMemory::new());
    for index in 0..5 {
        assert!(queue.push(output(index.to_string())));
    }
    let events = queue.drain(2);
    assert_eq!(events, vec![output("0"), output("1")]);
    assert_eq!(queue.drain(usize::MAX).len(), 3);
}

#[test]
fn push_blocks_at_the_item_limit_until_drained() {
    let queue = Arc::new(JobEventQueue::new(PluginMemory::new()));
    for index in 0..MAX_JOB_EVENT_QUEUE_ITEMS {
        assert!(queue.push(output(index.to_string())));
    }
    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let queue = Arc::clone(&queue);
        let done = Arc::clone(&done);
        thread::spawn(move || {
            queue.push(exited());
            done.store(true, Ordering::SeqCst);
        })
    };
    thread::sleep(Duration::from_millis(20));
    assert!(!done.load(Ordering::SeqCst));
    assert_eq!(queue.drain(1).len(), 1);
    writer.join().expect("writer joins");
    assert!(done.load(Ordering::SeqCst));
    let events = queue.drain(usize::MAX);
    assert_eq!(events.len(), MAX_JOB_EVENT_QUEUE_ITEMS);
    assert_eq!(events.last(), Some(&exited()));
}

#[test]
fn push_blocks_at_the_byte_limit_until_drained() {
    let queue = Arc::new(JobEventQueue::new(PluginMemory::new()));
    let chunk = "x".repeat(MAX_JOB_EVENT_QUEUE_BYTES / 2 + 1);
    assert!(queue.push(output(chunk.clone())));
    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let queue = Arc::clone(&queue);
        let done = Arc::clone(&done);
        let chunk = chunk.clone();
        thread::spawn(move || {
            queue.push(output(chunk));
            done.store(true, Ordering::SeqCst);
        })
    };
    thread::sleep(Duration::from_millis(20));
    assert!(!done.load(Ordering::SeqCst));
    assert_eq!(
        queue.drain(1),
        vec![output("x".repeat(MAX_JOB_EVENT_QUEUE_BYTES / 2 + 1))]
    );
    writer.join().expect("writer joins");
    assert!(done.load(Ordering::SeqCst));
    assert_eq!(queue.drain(usize::MAX).len(), 1);
}

#[test]
fn discard_clears_events_and_unblocks_writers() {
    let queue = Arc::new(JobEventQueue::new(PluginMemory::new()));
    for index in 0..MAX_JOB_EVENT_QUEUE_ITEMS {
        assert!(queue.push(output(index.to_string())));
    }
    let writer = {
        let queue = Arc::clone(&queue);
        thread::spawn(move || queue.push(exited()))
    };
    thread::sleep(Duration::from_millis(20));
    queue.discard();
    assert!(!writer.join().expect("writer joins"));
    assert!(queue.drain(usize::MAX).is_empty());
    assert!(!queue.push(output("after")));
}

#[test]
fn close_clears_events_and_unblocks_writers() {
    let queue = Arc::new(JobEventQueue::new(PluginMemory::new()));
    for index in 0..MAX_JOB_EVENT_QUEUE_ITEMS {
        assert!(queue.push(output(index.to_string())));
    }
    let writer = {
        let queue = Arc::clone(&queue);
        thread::spawn(move || queue.push(exited()))
    };
    thread::sleep(Duration::from_millis(20));
    queue.close();
    assert!(!writer.join().expect("writer joins"));
    assert!(queue.drain(usize::MAX).is_empty());
}

#[test]
fn queue_reports_live_event_bytes_to_plugin_memory() {
    let memory = PluginMemory::new();
    let queue = JobEventQueue::new(memory.clone());
    let event = output("hello");
    let size = event.size();
    assert!(queue.push(event));
    assert_eq!(memory.stats().event_bytes, size);
    assert_eq!(queue.drain(usize::MAX).len(), 1);
    assert_eq!(memory.stats().event_bytes, size);
    assert_eq!(memory.current_event_bytes(), 0);
}
