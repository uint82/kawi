use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use super::Session;

#[derive(Default)]
struct CountingWake(AtomicUsize);

impl Wake for CountingWake {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn filter_slice_yields_to_runtime_and_wakes() {
    let mut session = Session::new();
    assert!(session
        .state
        .files_mut()
        .unwrap()
        .handle_text("z")
        .is_some());
    let paths: String = (0..1500).map(|index| format!("file{index:04}\0")).collect();
    assert!(session.state.handle_output(true, &paths, false).is_none());
    let wake = Arc::new(CountingWake::default());
    let waker = Waker::from(Arc::clone(&wake));
    let mut context = Context::from_waker(&waker);
    assert!(matches!(session.poll(&mut context), Poll::Pending));
    assert!(session.state.files().unwrap().has_filter_work());
    assert_eq!(wake.0.load(Ordering::SeqCst), 1);
}

#[test]
fn filter_paints_publish_first_and_final_only() {
    let mut session = Session::new();
    let paths: String = (0..1500).map(|index| format!("file{index:04}\0")).collect();
    assert!(session.state.handle_output(true, &paths, false).is_none());
    let mut paints = Vec::new();
    while session.state.files().unwrap().has_filter_work() {
        if let Some(paint) = session.step_filter_paint() {
            paints.push(paint);
        }
    }
    assert_eq!(paints.len(), 2);
    assert!(paints[0]
        .lines
        .as_ref()
        .is_some_and(|rows| rows.len() == 256));
    assert!(paints[1].lines.is_some());
}
