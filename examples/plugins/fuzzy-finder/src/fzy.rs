//! Byte-oriented fzy matching and scoring, matching Telescope's default
//! `get_fzy_sorter`.
//!
//! Case folding is ASCII-only to match fzy's byte scoring; non-ASCII bytes
//! compare exactly. Lower sorter scores are better. Exact matches become `0.0`; matches that cannot
//! be scored, including empty queries and overlong paths, become `1.0`.

use std::cmp::Ordering;

pub const MATCH_MAX_LENGTH: usize = 1024;
pub const SCORE_GAP_LEADING: f64 = -0.005;
pub const SCORE_GAP_TRAILING: f64 = -0.005;
pub const SCORE_GAP_INNER: f64 = -0.01;
pub const SCORE_MATCH_CONSECUTIVE: f64 = 1.0;
pub const SCORE_MATCH_SLASH: f64 = 0.9;
pub const SCORE_MATCH_WORD: f64 = 0.8;
pub const SCORE_MATCH_CAPITAL: f64 = 0.7;
pub const SCORE_MATCH_DOT: f64 = 0.6;
pub const SCORE_MAX: f64 = f64::INFINITY;
pub const SCORE_MIN: f64 = f64::NEG_INFINITY;
pub const SCORE_OFFSET: f64 = 10.25;
pub const WORST_SORTER_SCORE: f64 = 1.0;

/// True when every byte of `needle` appears in order in `haystack`, ignoring
/// ASCII case. The empty needle matches everything.
pub fn has_match(needle: &str, haystack: &str) -> bool {
    let mut haystack = haystack.bytes().map(|byte| byte.to_ascii_lowercase());
    for needle in needle.bytes().map(|byte| byte.to_ascii_lowercase()) {
        loop {
            match haystack.next() {
                Some(byte) if byte == needle => break,
                Some(_) => {}
                None => return false,
            }
        }
    }
    true
}

/// Raw fzy score. Callers should check [`has_match`] first: equal lengths
/// return `SCORE_MAX` without comparing contents, because fzy assumes the
/// haystack already matches.
pub fn score(needle: &str, haystack: &str) -> f64 {
    Scorer::new().score(needle, haystack)
}

/// Convert a fuzzy match into a Telescope sorter score, or `None` when the
/// path does not match. Lower is better.
pub fn sorter_score(needle: &str, haystack: &str) -> Option<f64> {
    Scorer::new().sorter_score(needle, haystack)
}

/// Total order for results: score first, then shorter paths, then discovery
/// order so equal candidates do not shuffle between redraws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchKey {
    pub score: f64,
    pub path_len: usize,
    pub ordinal: usize,
}

/// One dynamic-programming row: which needle byte to match, the gap penalty
/// that applies after it, and whether this is the first needle byte.
#[derive(Debug, Clone, Copy)]
struct RowSpec {
    needle: u8,
    gap: f64,
    is_first: bool,
}

impl MatchKey {
    pub fn new(needle: &str, path: &str, ordinal: usize) -> Option<Self> {
        Scorer::new().rank(needle, path, ordinal)
    }

    pub fn cmp_best_first(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| self.path_len.cmp(&other.path_len))
            .then_with(|| self.ordinal.cmp(&other.ordinal))
    }

    pub fn is_better_than(&self, other: &Self) -> bool {
        self.cmp_best_first(other) == Ordering::Less
    }
}

/// Reusable fzy score workspace. Filtering ranks many paths with the same
/// query, so keeping the four rolling rows avoids four heap allocations per
/// candidate. Rows are overwritten completely on each score call.
pub struct Scorer {
    previous_d: Vec<f64>,
    previous_m: Vec<f64>,
    current_d: Vec<f64>,
    current_m: Vec<f64>,
}

impl Scorer {
    pub fn new() -> Self {
        let length = MATCH_MAX_LENGTH + 1;
        Self {
            previous_d: vec![SCORE_MIN; length],
            previous_m: vec![SCORE_MIN; length],
            current_d: vec![SCORE_MIN; length],
            current_m: vec![SCORE_MIN; length],
        }
    }

    /// Rolling-matrix fzy score. `D` ends the best match ending at a column;
    /// `M` ends the best match ending anywhere up to that column. The final
    /// `M` value includes trailing-gap penalties for the rest of the path.
    pub fn score(&mut self, needle: &str, haystack: &str) -> f64 {
        let n = needle.len();
        let m = haystack.len();
        if n == 0 || m == 0 || n > MATCH_MAX_LENGTH || m > MATCH_MAX_LENGTH {
            return SCORE_MIN;
        }
        if n == m {
            return SCORE_MAX;
        }
        let needle = needle.as_bytes();
        let haystack = haystack.as_bytes();
        for row in 1..=n {
            self.fill_row(
                RowSpec {
                    needle: needle[row - 1].to_ascii_lowercase(),
                    gap: if row == n {
                        SCORE_GAP_TRAILING
                    } else {
                        SCORE_GAP_INNER
                    },
                    is_first: row == 1,
                },
                haystack,
            );
            std::mem::swap(&mut self.previous_d, &mut self.current_d);
            std::mem::swap(&mut self.previous_m, &mut self.current_m);
        }
        self.previous_m[m]
    }

    fn fill_row(&mut self, spec: RowSpec, haystack: &[u8]) {
        let mut previous_score = SCORE_MIN;
        for column in 1..=haystack.len() {
            let matches = spec.needle == haystack[column - 1].to_ascii_lowercase();
            let score = if matches {
                self.match_score(spec, haystack, column)
            } else {
                SCORE_MIN
            };
            self.current_d[column] = score;
            previous_score = if matches {
                score.max(previous_score + spec.gap)
            } else {
                previous_score + spec.gap
            };
            self.current_m[column] = previous_score;
        }
    }

    fn match_score(&self, spec: RowSpec, haystack: &[u8], column: usize) -> f64 {
        if spec.is_first {
            return (column - 1) as f64 * SCORE_GAP_LEADING + match_bonus(haystack, column - 1);
        }
        if column == 1 {
            return SCORE_MIN;
        }
        let boundary = self.previous_m[column - 1] + match_bonus(haystack, column - 1);
        let consecutive = self.previous_d[column - 1] + SCORE_MATCH_CONSECUTIVE;
        boundary.max(consecutive)
    }

    /// Match first, then invert the fzy score into Telescope's lower-is-better
    /// range. `SCORE_OFFSET` is the magnitude of fzy's score floor, keeping
    /// the denominator positive for every finite score.
    pub fn sorter_score(&mut self, needle: &str, haystack: &str) -> Option<f64> {
        if !has_match(needle, haystack) {
            return None;
        }
        let score = self.score(needle, haystack);
        if score == SCORE_MIN {
            Some(WORST_SORTER_SCORE)
        } else {
            Some(1.0 / (score + SCORE_OFFSET))
        }
    }

    pub fn rank(&mut self, needle: &str, path: &str, ordinal: usize) -> Option<MatchKey> {
        let score = self.sorter_score(needle, path)?;
        Some(MatchKey {
            score,
            path_len: path.len(),
            ordinal,
        })
    }
}

impl Default for Scorer {
    fn default() -> Self {
        Self::new()
    }
}

/// Bonus for matching a byte after a boundary. Index zero behaves as if the
/// path started after a slash, matching fzy.
fn match_bonus(haystack: &[u8], index: usize) -> f64 {
    let current = haystack[index];
    let last = if index == 0 {
        b'/'
    } else {
        haystack[index - 1]
    };
    if last == b'/' {
        SCORE_MATCH_SLASH
    } else if matches!(last, b'-' | b'_' | b' ') {
        SCORE_MATCH_WORD
    } else if last == b'.' {
        SCORE_MATCH_DOT
    } else if last.is_ascii_lowercase() && current.is_ascii_uppercase() {
        SCORE_MATCH_CAPITAL
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
