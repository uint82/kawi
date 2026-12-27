//! Bounded storage for discovered paths.
//!
//! Paths are appended to one arena and addressed by ordinal. Duplicate
//! records stay separate because two entries can point at the same path from
//! different listers or spellings. The count and byte caps mirror the host's
//! per-job output budget, so an accepted listing always fits in guest memory.

pub const MAX_CANDIDATES: usize = 200_000;
pub const MAX_ARENA_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    len: usize,
}

/// Paths stored in discovery order. Overflow flags are sticky so a later
/// successful push cannot hide that the listing was incomplete.
#[derive(Debug, Default)]
pub struct Candidates {
    arena: String,
    spans: Vec<Span>,
    count_overflow: bool,
    arena_overflow: bool,
}

impl Candidates {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    pub fn arena_len(&self) -> usize {
        self.arena.len()
    }

    pub fn get(&self, ordinal: usize) -> Option<&str> {
        let span = self.spans.get(ordinal)?;
        self.arena.get(span.start..span.start + span.len)
    }

    /// Append a path if both caps allow it. A rejected path leaves the arena
    /// and ordinal sequence unchanged.
    pub fn push(&mut self, path: &str) -> bool {
        if self.spans.len() >= MAX_CANDIDATES {
            self.count_overflow = true;
            return false;
        }
        let end = self.arena.len() + path.len();
        if end > MAX_ARENA_BYTES {
            self.arena_overflow = true;
            return false;
        }
        let start = self.arena.len();
        self.arena.push_str(path);
        self.spans.push(Span {
            start,
            len: path.len(),
        });
        true
    }

    pub fn count_overflowed(&self) -> bool {
        self.count_overflow
    }

    pub fn arena_overflowed(&self) -> bool {
        self.arena_overflow
    }

    pub fn is_truncated(&self) -> bool {
        self.count_overflow || self.arena_overflow
    }
}

#[cfg(test)]
mod tests {
    use super::{Candidates, MAX_ARENA_BYTES, MAX_CANDIDATES};

    #[test]
    fn keeps_duplicate_paths_as_separate_ordinals() {
        let mut candidates = Candidates::new();
        assert!(candidates.push("a"));
        assert!(candidates.push("b"));
        assert!(candidates.push("a"));
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates.arena_len(), 3);
        assert_eq!(candidates.get(0), Some("a"));
        assert_eq!(candidates.get(1), Some("b"));
        assert_eq!(candidates.get(2), Some("a"));
        assert_eq!(candidates.get(3), None);
        assert!(!candidates.is_truncated());
    }

    #[test]
    fn stores_empty_and_unicode_paths() {
        let mut candidates = Candidates::new();
        assert!(candidates.push(""));
        assert!(candidates.push("caf\u{e9}/\u{1f600}"));
        assert_eq!(candidates.get(0), Some(""));
        assert_eq!(candidates.get(1), Some("caf\u{e9}/\u{1f600}"));
    }

    #[test]
    fn rejects_the_candidate_past_the_count_cap() {
        let mut candidates = Candidates::new();
        for _ in 0..MAX_CANDIDATES {
            assert!(candidates.push(""));
        }
        assert_eq!(candidates.len(), MAX_CANDIDATES);
        assert!(!candidates.count_overflowed());
        assert!(!candidates.push("one-more"));
        assert_eq!(candidates.len(), MAX_CANDIDATES);
        assert!(candidates.count_overflowed());
        assert!(!candidates.arena_overflowed());
        assert!(candidates.is_truncated());
    }

    #[test]
    fn accepts_an_arena_at_the_exact_byte_cap() {
        let mut candidates = Candidates::new();
        let path = "a".repeat(MAX_ARENA_BYTES);
        assert!(candidates.push(&path));
        assert_eq!(candidates.arena_len(), MAX_ARENA_BYTES);
        assert_eq!(candidates.get(0), Some(path.as_str()));
        assert!(!candidates.arena_overflowed());
        assert!(!candidates.push("b"));
        assert!(candidates.arena_overflowed());
        assert!(!candidates.count_overflowed());
        assert!(candidates.is_truncated());
        assert_eq!(candidates.get(0), Some(path.as_str()));
    }

    #[test]
    fn rejected_arena_entry_does_not_advance_count() {
        let mut candidates = Candidates::new();
        let path = "a".repeat(MAX_ARENA_BYTES - 2);
        assert!(candidates.push(&path));
        assert!(!candidates.push("xyz"));
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates.arena_len(), MAX_ARENA_BYTES - 2);
        assert!(candidates.arena_overflowed());
    }
}
