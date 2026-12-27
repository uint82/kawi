use super::{
    has_match, score, sorter_score, MatchKey, Scorer, MATCH_MAX_LENGTH, SCORE_GAP_INNER,
    SCORE_GAP_LEADING, SCORE_GAP_TRAILING, SCORE_MATCH_CAPITAL, SCORE_MATCH_CONSECUTIVE,
    SCORE_MATCH_DOT, SCORE_MATCH_SLASH, SCORE_MATCH_WORD, SCORE_MAX, SCORE_MIN, WORST_SORTER_SCORE,
};

fn assert_score_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn empty_query_matches_every_haystack() {
    assert!(has_match("", ""));
    assert!(has_match("", "a/b"));
}

#[test]
fn nonempty_query_needs_every_byte_in_order() {
    assert!(has_match("abc", "a/b/c"));
    assert!(!has_match("abc", "acb"));
    assert!(!has_match("abc", "ab"));
}

#[test]
fn matching_folds_ascii_case_only() {
    assert!(has_match("FiLe", "Find/Files"));
    assert!(!has_match("\u{e9}", "\u{c9}"));
    assert!(has_match("\u{e9}", "caf\u{e9}"));
    assert!(!has_match("\u{c9}", "caf\u{e9}"));
}

#[test]
fn gap_penalties_match_the_reference_fzy_vectors() {
    assert_score_close(score("a", "*a"), SCORE_GAP_LEADING);
    assert_score_close(score("a", "*ba"), SCORE_GAP_LEADING * 2.0);
    assert_score_close(
        score("a", "**a*"),
        SCORE_GAP_LEADING * 2.0 + SCORE_GAP_TRAILING,
    );
    assert_score_close(
        score("a", "**a**"),
        SCORE_GAP_LEADING * 2.0 + SCORE_GAP_TRAILING * 2.0,
    );
    assert_score_close(
        score("aa", "**aa**"),
        SCORE_GAP_LEADING * 2.0 + SCORE_MATCH_CONSECUTIVE + SCORE_GAP_TRAILING * 2.0,
    );
    assert_score_close(
        score("aa", "**a*a**"),
        SCORE_GAP_LEADING * 2.0 + SCORE_GAP_INNER + SCORE_GAP_TRAILING * 2.0,
    );
}

#[test]
fn consecutive_matches_add_one_per_adjacent_byte() {
    assert_score_close(
        score("aa", "*aa"),
        SCORE_GAP_LEADING + SCORE_MATCH_CONSECUTIVE,
    );
    assert_score_close(
        score("aaa", "*aaa"),
        SCORE_GAP_LEADING + SCORE_MATCH_CONSECUTIVE * 2.0,
    );
    assert_score_close(
        score("aaa", "*a*aa"),
        SCORE_GAP_LEADING + SCORE_GAP_INNER + SCORE_MATCH_CONSECUTIVE,
    );
}

#[test]
fn boundary_bonus_weights_match_the_reference_fzy_vectors() {
    assert_score_close(score("a", "/a"), SCORE_GAP_LEADING + SCORE_MATCH_SLASH);
    assert_score_close(score("a", "bA"), SCORE_GAP_LEADING + SCORE_MATCH_CAPITAL);
    assert_score_close(score("a", ".a"), SCORE_GAP_LEADING + SCORE_MATCH_DOT);
    assert_score_close(score("a", "-a"), SCORE_GAP_LEADING + SCORE_MATCH_WORD);
    assert_score_close(
        score("a", "*a.a"),
        SCORE_GAP_LEADING * 3.0 + SCORE_MATCH_DOT,
    );
}

#[test]
fn reference_preference_examples_keep_their_order() {
    assert!(score("amor", "app/models/order") > score("amor", "app/models/zrder"));
    assert!(score("gemfil", "Gemfile.lock") < score("gemfil", "Gemfile"));
    assert!(score("test", "testing") > score("test", "/testing"));
}

#[test]
fn empty_and_overlong_scores_are_minimum() {
    assert_eq!(score("", "abc"), SCORE_MIN);
    assert_eq!(score("abc", ""), SCORE_MIN);
    assert_eq!(score(&"a".repeat(MATCH_MAX_LENGTH + 1), "abc"), SCORE_MIN);
    assert_eq!(score("a", &"a".repeat(MATCH_MAX_LENGTH + 1)), SCORE_MIN);
}

#[test]
fn equal_length_scores_are_maximum() {
    assert_eq!(score("abc", "abc"), SCORE_MAX);
    assert_eq!(score("a", "A"), SCORE_MAX);
}

#[test]
fn sorter_maps_extremes_and_rejects_nonmatches() {
    assert_eq!(sorter_score("", "abc"), Some(WORST_SORTER_SCORE));
    assert_eq!(sorter_score("abc", "abc"), Some(0.0));
    assert_eq!(sorter_score("abc", "ab"), None);
    assert_eq!(
        sorter_score("a", &"a".repeat(MATCH_MAX_LENGTH + 1)),
        Some(WORST_SORTER_SCORE)
    );
    assert_eq!(sorter_score(&"a".repeat(MATCH_MAX_LENGTH + 1), "abc"), None);
    assert_eq!(
        sorter_score(
            &"a".repeat(MATCH_MAX_LENGTH + 1),
            &"a".repeat(MATCH_MAX_LENGTH + 1)
        ),
        Some(WORST_SORTER_SCORE)
    );
}

#[test]
fn query_case_does_not_change_ascii_scores() {
    assert_eq!(score("AbC", "xABC"), score("abc", "xABC"));
    assert_eq!(sorter_score("AbC", "xABC"), sorter_score("abc", "xABC"));
}

#[test]
fn consecutive_matches_beat_gapped_matches() {
    assert!(score("abc", "abcx") > score("abc", "a-b-c-x"));
}

#[test]
fn boundary_bonuses_rank_slash_word_capital_dot_then_plain() {
    let slash = score("x", "a/x");
    let word = score("x", "a-x");
    let capital = score("x", "abX");
    let dot = score("x", "a.x");
    let plain = score("x", "abx");
    assert!(slash > word);
    assert!(word > capital);
    assert!(capital > dot);
    assert!(dot > plain);
}

#[test]
fn leading_gaps_score_below_late_matches() {
    assert!(score("x", "x....") > score("x", "....x"));
}

#[test]
fn non_ascii_bytes_are_scored_without_case_folding() {
    let scored = score("\u{e9}", "x\u{e9}y");
    assert!(scored > SCORE_MIN);
    assert!(scored < SCORE_MAX);
    assert_eq!(sorter_score("\u{c9}", "x\u{e9}y"), None);
}

#[test]
fn reusable_scorer_matches_fresh_scores() {
    let mut scorer = Scorer::new();
    let cases = [
        ("abc", "a-b-c"),
        ("zz", "zz"),
        ("", "anything"),
        ("x", "a/x"),
        ("\u{e9}", "x\u{e9}y"),
    ];
    for (needle, haystack) in cases {
        assert_eq!(scorer.score(needle, haystack), score(needle, haystack));
    }
}

#[test]
fn match_keys_break_equal_scores_by_length_then_ordinal() {
    let short_late = MatchKey::new("", "a", 5);
    let short_early = MatchKey::new("", "b", 2);
    let long = MatchKey::new("", "aa", 0);
    let (Some(short_late), Some(short_early), Some(long)) = (short_late, short_early, long) else {
        panic!("empty queries match");
    };
    assert!(short_early.is_better_than(&short_late));
    assert!(short_late.is_better_than(&long));
}

#[test]
fn equal_nonempty_scores_break_by_ordinal() {
    let first = MatchKey::new("a", "a/", 7);
    let second = MatchKey::new("a", "a-", 3);
    let (Some(first), Some(second)) = (first, second) else {
        panic!("queries match");
    };
    assert_eq!(first.score, second.score);
    assert!(second.is_better_than(&first));
}

#[test]
fn match_keys_use_utf8_byte_lengths_for_ties() {
    let short = MatchKey::new("", "b", 1).expect("empty query matches");
    let unicode = MatchKey::new("", "\u{e9}", 0).expect("empty query matches");
    let other = MatchKey::new("", "aa", 2).expect("empty query matches");
    assert_eq!(short.path_len, 1);
    assert_eq!(unicode.path_len, 2);
    assert_eq!(other.path_len, 2);
    assert!(short.is_better_than(&unicode));
    assert!(unicode.is_better_than(&other));
}
