//! Query editing and byte accounting.
//!
//! The overlay limits are byte-based, so the query tracks UTF-8 bytes while
//! editing by scalar value. Rejecting a scalar that would cross the cap keeps
//! the buffer valid UTF-8; there is no partial character to repair later.

/// Maximum query size accepted from typing or paste.
pub const MAX_QUERY_BYTES: usize = 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    text: String,
}

/// What one edit changed. `limit_reached` is true only when input was
/// discarded because the next scalar did not fit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueryUpdate {
    pub changed: bool,
    pub limit_reached: bool,
}

impl Query {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// UTF-8 byte length, not scalar count.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Append printable scalars, stopping at the first one that would exceed
    /// the cap. Later input is dropped because accepting it would reorder text.
    pub fn append_text(&mut self, input: &str) -> QueryUpdate {
        let mut changed = false;
        let mut limit_reached = false;
        for character in input.chars() {
            if character.is_control() {
                continue;
            }
            if self.text.len() + character.len_utf8() > MAX_QUERY_BYTES {
                limit_reached = true;
                break;
            }
            self.text.push(character);
            changed = true;
        }
        QueryUpdate {
            changed,
            limit_reached,
        }
    }

    /// Remove one Unicode scalar from the end.
    pub fn backspace(&mut self) -> bool {
        let Some(character) = self.text.chars().next_back() else {
            return false;
        };
        self.text.truncate(self.text.len() - character.len_utf8());
        true
    }

    /// Clear everything, reporting whether there was anything to clear.
    pub fn clear(&mut self) -> bool {
        if self.text.is_empty() {
            return false;
        }
        self.text.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Query, MAX_QUERY_BYTES};

    #[test]
    fn starts_empty() {
        let query = Query::new();
        assert!(query.is_empty());
        assert_eq!(query.len(), 0);
        assert_eq!(query.text(), "");
    }

    #[test]
    fn appends_printable_text() {
        let mut query = Query::new();
        let update = query.append_text("caf\u{e9} \u{1f600}");
        assert!(update.changed);
        assert!(!update.limit_reached);
        assert_eq!(query.text(), "caf\u{e9} \u{1f600}");
        assert_eq!(query.len(), "caf\u{e9} \u{1f600}".len());
    }

    #[test]
    fn ignores_control_characters() {
        let mut query = Query::new();
        let input = "a\u{0}\t\n\u{1b}\u{7f}\u{85}b";
        let update = query.append_text(input);
        assert!(update.changed);
        assert!(!update.limit_reached);
        assert_eq!(query.text(), "ab");
    }

    #[test]
    fn ignores_input_that_only_contains_controls() {
        let mut query = Query::new();
        let update = query.append_text("\u{0}\r\n\u{1b}\u{9b}");
        assert!(!update.changed);
        assert!(!update.limit_reached);
        assert!(query.is_empty());
    }

    #[test]
    fn accepts_exactly_the_query_cap() {
        let mut query = Query::new();
        let input = "a".repeat(MAX_QUERY_BYTES);
        let update = query.append_text(&input);
        assert!(update.changed);
        assert!(!update.limit_reached);
        assert_eq!(query.len(), MAX_QUERY_BYTES);
        assert_eq!(query.text(), input);
    }

    #[test]
    fn drops_input_past_the_query_cap() {
        let mut query = Query::new();
        query.append_text(&"a".repeat(MAX_QUERY_BYTES));
        let update = query.append_text("b");
        assert!(!update.changed);
        assert!(update.limit_reached);
        assert_eq!(query.len(), MAX_QUERY_BYTES);
        assert!(query.text().chars().all(|character| character == 'a'));
    }

    #[test]
    fn keeps_a_multibyte_scalar_inside_the_cap() {
        let mut query = Query::new();
        query.append_text(&"a".repeat(MAX_QUERY_BYTES - 2));
        let update = query.append_text("\u{e9}");
        assert!(update.changed);
        assert!(!update.limit_reached);
        assert_eq!(query.len(), MAX_QUERY_BYTES);
        assert!(query.text().ends_with('\u{e9}'));
    }

    #[test]
    fn rejects_a_scalar_that_would_cross_the_cap() {
        let mut query = Query::new();
        query.append_text(&"a".repeat(MAX_QUERY_BYTES - 1));
        let update = query.append_text("\u{e9}a");
        assert!(!update.changed);
        assert!(update.limit_reached);
        assert_eq!(query.text(), "a".repeat(MAX_QUERY_BYTES - 1));
    }

    #[test]
    fn keeps_the_fitting_prefix_before_a_scalar_over_the_cap() {
        let mut query = Query::new();
        query.append_text(&"a".repeat(MAX_QUERY_BYTES - 1));
        let update = query.append_text("b\u{e9}c");
        assert!(update.changed);
        assert!(update.limit_reached);
        assert_eq!(query.len(), MAX_QUERY_BYTES);
        assert!(query.text().ends_with('b'));
    }

    #[test]
    fn backspace_removes_one_unicode_scalar() {
        let mut query = Query::new();
        query.append_text("a\u{e9}\u{1f600}");
        assert!(query.backspace());
        assert_eq!(query.text(), "a\u{e9}");
        assert!(query.backspace());
        assert_eq!(query.text(), "a");
        assert!(query.backspace());
        assert!(query.is_empty());
        assert!(!query.backspace());
    }

    #[test]
    fn clear_reports_whether_it_changed_the_query() {
        let mut query = Query::new();
        assert!(!query.clear());
        query.append_text("abc");
        assert!(query.clear());
        assert!(query.is_empty());
        assert!(!query.clear());
    }
}
