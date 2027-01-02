use super::{GrepResults, MAX_RESULTS};
use crate::grep::parser::{GrepRecord, MAX_MATCH_TEXT_BYTES, MAX_PATH_BYTES};
use crate::grep::results::MAX_ARENA_BYTES;

fn record(path: &str, text: &str) -> GrepRecord {
    GrepRecord {
        path: path.to_string(),
        line: 2,
        column: 3,
        text: text.to_string(),
    }
}

#[test]
fn stores_and_accepts_matches_in_insertion_order() {
    let mut results = GrepResults::new();
    assert!(results.push(record("a.rs", "first")));
    assert!(results.push(record("a.rs", "second")));
    assert_eq!(results.len(), 2);
    let first = results.get(0).expect("first");
    assert_eq!(
        (first.path, first.line, first.column, first.text),
        ("a.rs", 2, 3, "first")
    );
    assert_eq!(results.get(1).expect("second").text, "second");
    let accepted = results.accept(1).expect("accepted");
    assert_eq!(accepted.path, "a.rs");
    assert_eq!(accepted.text, "second");
    assert!(!results.is_truncated());
}

#[test]
fn count_cap_rejects_only_later_matches() {
    let mut results = GrepResults::new();
    for _ in 0..MAX_RESULTS {
        assert!(results.push(record("", "")));
    }
    assert!(!results.push(record("late", "late")));
    assert_eq!(results.len(), MAX_RESULTS);
    assert!(results.count_overflowed());
    assert!(!results.arena_overflowed());
}

#[test]
fn per_field_caps_reject_oversized_records() {
    let mut results = GrepResults::new();
    assert!(!results.push(record(&"p".repeat(MAX_PATH_BYTES + 1), "ok")));
    assert!(results.is_empty());
    assert!(results.arena_overflowed());
    let mut results = GrepResults::new();
    assert!(!results.push(record("ok", &"t".repeat(MAX_MATCH_TEXT_BYTES + 1))));
    assert!(results.is_empty());
    assert!(results.arena_overflowed());
}

#[test]
fn arena_cap_counts_path_and_text_together() {
    let mut results = GrepResults::new();
    let path = "p".repeat(MAX_PATH_BYTES);
    let text = "t".repeat(MAX_MATCH_TEXT_BYTES);
    let per_record = path.len() + text.len();
    let fitting = MAX_ARENA_BYTES / per_record;
    for _ in 0..fitting {
        assert!(results.push(record(&path, &text)));
    }
    assert_eq!(results.arena_len(), fitting * per_record);
    assert!(!results.push(record(&path, &text)));
    assert_eq!(results.len(), fitting);
    assert!(results.arena_overflowed());
}
