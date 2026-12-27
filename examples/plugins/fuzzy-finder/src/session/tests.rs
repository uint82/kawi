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
    assert!(session.state.handle_text("z").is_some());
    let paths: String = (0..1500).map(|index| format!("file{index:04}\0")).collect();
    assert!(session.state.handle_output(true, &paths, false).is_none());
    let wake = Arc::new(CountingWake::default());
    let waker = Waker::from(Arc::clone(&wake));
    let mut context = Context::from_waker(&waker);
    assert!(matches!(session.poll(&mut context), Poll::Pending));
    assert!(session.state.has_filter_work());
    assert_eq!(wake.0.load(Ordering::SeqCst), 1);
}
