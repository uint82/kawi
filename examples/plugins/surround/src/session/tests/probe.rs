use super::super::verify::same_state;
use super::{position, visual_state};

#[test]
fn accepts_an_unchanged_control_probe_state() {
    let original = visual_state();
    assert!(same_state(&original, &visual_state()));
}

#[test]
fn rejects_any_changed_control_probe_state_field() {
    let original = visual_state();
    let mut changed = visual_state();
    changed.buffer = 8;
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.revision = 12;
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.path = None;
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.language = None;
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.mode = "normal".to_string();
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.cursor = position(0, 2);
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.selection = None;
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.selection = Some(super::host_selection(position(0, 0), position(0, 3)));
    assert!(!same_state(&original, &changed));
    let mut changed = visual_state();
    changed.text = Some("alpha".to_string());
    assert!(!same_state(&original, &changed));
}
