use crate::config::Settings;
use crate::eligibility::BufferSnapshot;
use crate::job::ActiveJob;
use crate::state::{FormatRequest, Origin, RuntimeState};

fn snapshot(buffer: u64) -> BufferSnapshot {
    BufferSnapshot {
        buffer,
        revision: 1,
        text: "fn main() {}".to_string(),
    }
}

fn settings(timeout_ms: u32) -> Settings {
    Settings {
        format_after_save: false,
        edition: "2021".to_string(),
        timeout_ms,
    }
}

fn attach(runtime: &mut RuntimeState, buffer: u64, job: u64, timer: u64, timeout_ms: u32) {
    let request = FormatRequest::new(snapshot(buffer), settings(timeout_ms), Origin::Manual);
    runtime.attach(request, ActiveJob::for_test(job), timer);
}

#[test]
fn returns_the_active_session_for_its_job() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    assert!(runtime.take_for_job(8).is_none());
    let session = runtime.take_for_job(7).expect("matching job");
    assert_eq!(session.job.id(), 7);
    assert_eq!(session.timer, 3);
    assert_eq!(session.snapshot.revision, 1);
    assert_eq!(session.settings.timeout_ms, 1000);
    assert_eq!(session.origin, Origin::Manual);
    assert_eq!(session.retries, 0);
}

#[test]
fn timer_fire_removes_the_matching_session() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    assert!(runtime.take_for_timer(4).is_none());
    assert!(runtime.take_for_timer(3).is_some());
    assert!(runtime.take_for_timer(3).is_none());
}

#[test]
fn cancels_by_buffer_and_keeps_other_buffers() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    assert!(runtime.cancel_buffer(2).is_none());
    assert!(runtime.cancel_buffer(1).is_some());
    assert!(runtime.cancel_buffer(1).is_none());
}

#[test]
fn cancels_the_active_session_when_switching_to_another_buffer() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    assert!(runtime.cancel_switch(1).is_none());
    assert!(runtime.cancel_switch(2).is_some());
    assert!(runtime.cancel_switch(2).is_none());
}

#[test]
fn restores_a_detached_session_when_nothing_replaced_it() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    let session = runtime.take_for_job(7).expect("matching job");
    assert!(runtime.restore(session).is_none());
}

#[test]
fn rejects_restoring_a_session_replaced_by_a_newer_one() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    let session = runtime.take_for_job(7).expect("matching job");
    attach(&mut runtime, 2, 8, 4, 1000);
    assert!(runtime.restore(session).is_some());
}

#[test]
fn a_matching_save_consumes_the_pending_save_token() {
    let mut runtime = RuntimeState::new();
    runtime.expect_save(1);
    assert!(runtime.consume_save(1));
    assert!(!runtime.consume_save(1));
}

#[test]
fn a_failed_save_clears_the_pending_save_token() {
    let mut runtime = RuntimeState::new();
    runtime.expect_save(1);
    runtime.clear_save(1);
    assert!(!runtime.consume_save(1));
}

#[test]
fn closing_a_buffer_clears_its_session_and_save_token() {
    let mut runtime = RuntimeState::new();
    attach(&mut runtime, 1, 7, 3, 1000);
    runtime.expect_save(1);
    runtime.expect_save(2);
    assert!(runtime.close_buffer(1).is_some());
    assert!(!runtime.consume_save(1));
    assert!(runtime.consume_save(2));
    assert!(runtime.close_buffer(1).is_none());
}
