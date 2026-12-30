use std::sync::Arc;

use crate::limits::{MAX_LINE_COUNT, MAX_TEXT_BYTES};

#[derive(Default)]
pub struct BaselineCache {
    entry: Option<(String, Arc<Vec<String>>)>,
}

impl BaselineCache {
    pub fn get(&self, hash: &str) -> Option<Arc<Vec<String>>> {
        self.entry
            .as_ref()
            .filter(|(key, _)| key == hash)
            .map(|(_, lines)| Arc::clone(lines))
    }

    pub fn store(&mut self, hash: &str, lines: Vec<String>) -> bool {
        if !fits_limits(&lines) {
            return false;
        }
        self.entry = Some((hash.to_string(), Arc::new(lines)));
        true
    }
}

fn fits_limits(lines: &[String]) -> bool {
    if lines.len() > MAX_LINE_COUNT {
        return false;
    }
    let Some(bytes) = lines
        .iter()
        .try_fold(0usize, |total, line| total.checked_add(line.len() + 1))
    else {
        return false;
    };
    bytes <= MAX_TEXT_BYTES + MAX_LINE_COUNT
}

#[cfg(test)]
mod tests {
    use super::BaselineCache;

    #[test]
    fn empty_blob_is_a_valid_cached_entry() {
        let mut cache = BaselineCache::default();
        assert!(cache.store("abc", Vec::new()));
        assert_eq!(cache.get("abc").unwrap().len(), 0);
    }

    #[test]
    fn same_hash_hits_and_a_different_hash_replaces_the_entry() {
        let mut cache = BaselineCache::default();
        assert!(cache.get("a").is_none());
        assert!(cache.store("a", vec!["one".to_string()]));
        assert_eq!(*cache.get("a").unwrap(), vec!["one".to_string()]);
        assert!(cache.get("b").is_none());
        assert!(cache.store("b", vec!["two".to_string()]));
        assert!(cache.get("a").is_none());
        assert_eq!(*cache.get("b").unwrap(), vec!["two".to_string()]);
    }

    #[test]
    fn oversized_line_lists_are_not_cached() {
        let mut cache = BaselineCache::default();
        let lines = vec!["x".to_string(); crate::limits::MAX_LINE_COUNT + 1];
        assert!(!cache.store("huge", lines));
        assert!(cache.get("huge").is_none());
    }
}
