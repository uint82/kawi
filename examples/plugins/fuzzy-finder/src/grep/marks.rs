//! Marked grep rows and replace-all eligibility.
//!
//! Marks are indices into the current result list. Starting a new search
//! clears both, so an old index can never select a different match.
//! Replace-all waits for a complete, untruncated stream because a partial
//! list cannot report an honest match count.

use std::collections::BTreeSet;

use crate::display;
use crate::grep::AcceptedMatch;
use crate::session::Paint;

use super::state::{GrepState, Phase};

pub(super) const MARKED_ROW_PREFIX: &str = "* ";
const REPLACE_ALL_INCOMPLETE: &str = "search is not complete";
const REPLACE_ALL_TRUNCATED: &str = "search results are truncated";

#[derive(Default)]
pub(super) struct MarkSet {
    rows: BTreeSet<usize>,
}

impl MarkSet {
    pub(super) fn clear(&mut self) {
        self.rows.clear();
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn contains(&self, index: usize) -> bool {
        self.rows.contains(&index)
    }

    pub(super) fn toggle(&mut self, index: usize) {
        if !self.rows.remove(&index) {
            self.rows.insert(index);
        }
    }

    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().copied()
    }
}

impl GrepState {
    pub fn toggle_mark(&mut self) -> Option<Paint> {
        let index = self.viewport.selected()?;
        self.results.get(index)?;
        self.marks.toggle(index);
        Some(self.paint(Some(self.result_lines())))
    }

    pub fn has_marks(&self) -> bool {
        self.marks.len() > 0
    }

    pub fn marked_targets(&self) -> Vec<AcceptedMatch> {
        self.marks
            .iter()
            .filter_map(|index| self.results.accept(index))
            .collect()
    }

    pub fn all_targets(&self) -> Vec<AcceptedMatch> {
        (0..self.results.len())
            .filter_map(|index| self.results.accept(index))
            .collect()
    }

    pub fn replace_all_block_reason(&self) -> Option<&'static str> {
        match self.phase {
            Phase::Complete if !self.is_truncated() => None,
            Phase::Complete => Some(REPLACE_ALL_TRUNCATED),
            _ => Some(REPLACE_ALL_INCOMPLETE),
        }
    }

    pub(super) fn marked_row(&self, index: usize, row: String) -> String {
        if self.marks.contains(index) {
            format!("{MARKED_ROW_PREFIX}{row}")
        } else {
            row
        }
    }

    pub(super) fn marked_status(&self, info: &display::StatusInfo<'_>) -> String {
        display::status_with_marks(info, self.marks.len())
    }
}
