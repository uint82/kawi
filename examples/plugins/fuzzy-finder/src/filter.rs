//! Incremental ranking over the candidate arena.
//!
//! A generation is a query edit. Any work holding the old generation is
//! dropped at a slice boundary instead of publishing stale rows. Filtering
//! can resume from a cursor when more candidates arrive, while a bounded heap
//! keeps only the best rows and still counts every match.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::candidates::Candidates;
use crate::fzy::{MatchKey, Scorer};

pub const TOP_RESULTS: usize = 1000;
/// Candidates processed per slice so queued input and cancellation get a turn
/// between bounded amounts of scoring work.
pub const FILTER_SLICE: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepStats {
    pub processed: usize,
    pub results_changed: bool,
    pub has_more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterStep {
    Stale,
    Current(StepStats),
}

/// Reverses `MatchKey` order so `BinaryHeap::peek` exposes the worst result.
/// That makes replacing it on each better candidate constant time and avoids
/// sorting all matches.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ranked(MatchKey);

impl Eq for Ranked {}

impl Ord for Ranked {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp_best_first(&other.0)
    }
}

impl PartialOrd for Ranked {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub struct Filter {
    generation: u64,
    query: String,
    cursor: usize,
    total_matches: usize,
    heap: BinaryHeap<Ranked>,
    results: Vec<MatchKey>,
    results_dirty: bool,
    scorer: Scorer,
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

impl Filter {
    pub fn new() -> Self {
        Self {
            generation: 0,
            query: String::new(),
            cursor: 0,
            total_matches: 0,
            heap: BinaryHeap::new(),
            results: Vec::new(),
            results_dirty: false,
            scorer: Scorer::new(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Start a new generation and discard all rows from the previous query.
    /// The generation changes on every edit, even when the text is identical,
    /// so in-flight work from the old query cannot be mistaken for current.
    pub fn set_query(&mut self, query: &str) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.query.clear();
        self.query.push_str(query);
        self.cursor = 0;
        self.total_matches = 0;
        self.heap.clear();
        self.results.clear();
        self.results_dirty = false;
        self.generation
    }

    pub fn accepts(&self, generation: u64) -> bool {
        generation == self.generation
    }

    pub fn has_pending(&self, candidates: &Candidates) -> bool {
        self.cursor < candidates.len()
    }

    pub fn visible_results(&self, generation: u64) -> Option<&[MatchKey]> {
        self.accepts(generation).then_some(self.results.as_slice())
    }

    pub fn results(&self) -> &[MatchKey] {
        &self.results
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn total_matches(&self) -> usize {
        self.total_matches
    }

    pub fn next_slice(&mut self, generation: u64, candidates: &Candidates) -> FilterStep {
        self.step(generation, candidates, FILTER_SLICE)
    }

    pub fn next_slice_deferred(&mut self, generation: u64, candidates: &Candidates) -> FilterStep {
        self.run_slice(generation, candidates, FILTER_SLICE)
    }

    /// Process at most `limit` candidates for `generation`. A stale caller
    /// gets `FilterStep::Stale` without touching the cursor or results.
    pub fn step(&mut self, generation: u64, candidates: &Candidates, limit: usize) -> FilterStep {
        let step = self.run_slice(generation, candidates, limit);
        if matches!(step, FilterStep::Current(_)) {
            self.sync_results();
        }
        step
    }

    pub fn sync_results(&mut self) {
        if self.results_dirty {
            self.rebuild_results();
        }
    }

    fn run_slice(&mut self, generation: u64, candidates: &Candidates, limit: usize) -> FilterStep {
        if !self.accepts(generation) {
            return FilterStep::Stale;
        }
        let available = candidates.len().saturating_sub(self.cursor);
        let processed = available.min(limit);
        let end = self.cursor + processed;
        let heap_changed = self.score_candidates(candidates, end);
        self.cursor = end;
        if heap_changed {
            self.results_dirty = true;
        }
        FilterStep::Current(StepStats {
            processed,
            results_changed: heap_changed,
            has_more: self.cursor < candidates.len(),
        })
    }

    fn score_candidates(&mut self, candidates: &Candidates, end: usize) -> bool {
        let mut heap_changed = false;
        for ordinal in self.cursor..end {
            let Some(path) = candidates.get(ordinal) else {
                continue;
            };
            let key = {
                let Self { query, scorer, .. } = self;
                scorer.rank(query, path, ordinal)
            };
            if let Some(key) = key {
                self.total_matches += 1;
                heap_changed |= self.insert(key);
            }
        }
        heap_changed
    }

    fn insert(&mut self, key: MatchKey) -> bool {
        if self.heap.len() < TOP_RESULTS {
            self.heap.push(Ranked(key));
            return true;
        }
        if self
            .heap
            .peek()
            .is_some_and(|worst| key.is_better_than(&worst.0))
        {
            self.heap.pop();
            self.heap.push(Ranked(key));
            return true;
        }
        false
    }

    // Rebuilt only when the heap changed, so slices with no new top results
    // leave the visible order untouched.
    fn rebuild_results(&mut self) {
        self.results.clear();
        self.results.extend(self.heap.iter().map(|entry| entry.0));
        self.results
            .sort_by(|left, right| left.cmp_best_first(right));
        self.results_dirty = false;
    }
}

#[cfg(test)]
mod tests;
