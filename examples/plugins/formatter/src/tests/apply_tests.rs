use crate::apply::matches;
use crate::eligibility::BufferSnapshot;

fn snapshot() -> BufferSnapshot {
    BufferSnapshot {
        buffer: 1,
        revision: 3,
        text: "fn main() {}".to_string(),
    }
}

#[test]
fn a_snapshot_matches_the_same_buffer_and_revision() {
    assert!(matches(&snapshot(), 1, 3));
}

#[test]
fn a_stale_session_never_matches_a_newer_revision() {
    assert!(!matches(&snapshot(), 1, 4));
}

#[test]
fn a_stale_session_never_matches_another_buffer() {
    assert!(!matches(&snapshot(), 2, 3));
}
