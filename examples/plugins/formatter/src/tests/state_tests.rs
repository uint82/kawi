use crate::job::ActiveJob;
use crate::state::RuntimeState;

#[test]
fn returns_the_active_session_for_its_job() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    assert!(runtime.take_for_job(8).is_none());
    let session = runtime.take_for_job(7).expect("matching job");
    assert_eq!(session.job.id(), 7);
    assert_eq!(session.timer, 3);
    assert_eq!(session.timeout_ms, 1000);
}

#[test]
fn timer_fire_removes_the_matching_session() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    assert!(runtime.take_for_timer(4).is_none());
    assert!(runtime.take_for_timer(3).is_some());
    assert!(runtime.take_for_timer(3).is_none());
}

#[test]
fn cancels_by_buffer_and_keeps_other_buffers() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    assert!(runtime.cancel_buffer(2).is_none());
    assert!(runtime.cancel_buffer(1).is_some());
    assert!(runtime.cancel_buffer(1).is_none());
}

#[test]
fn cancels_the_active_session_when_switching_to_another_buffer() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    assert!(runtime.cancel_switch(1).is_none());
    assert!(runtime.cancel_switch(2).is_some());
    assert!(runtime.cancel_switch(2).is_none());
}

#[test]
fn restores_a_detached_session_when_nothing_replaced_it() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    let session = runtime.take_for_job(7).expect("matching job");
    assert!(runtime.restore(session).is_ok());
}

#[test]
fn rejects_restoring_a_session_replaced_by_a_newer_one() {
    let mut runtime = RuntimeState::new();
    runtime.attach(1, ActiveJob::for_test(7), 3, 1000);
    let session = runtime.take_for_job(7).expect("matching job");
    runtime.attach(2, ActiveJob::for_test(8), 4, 1000);
    assert!(runtime.restore(session).is_err());
}
