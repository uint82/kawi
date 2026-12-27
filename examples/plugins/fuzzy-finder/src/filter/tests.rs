use super::{Filter, FilterStep, StepStats, TOP_RESULTS};
use crate::candidates::Candidates;

fn candidates(paths: &[&str]) -> Candidates {
    let mut store = Candidates::new();
    for path in paths {
        assert!(store.push(path));
    }
    store
}

fn ordinals(filter: &Filter) -> Vec<usize> {
    filter
        .results()
        .iter()
        .map(|result| result.ordinal)
        .collect()
}

#[test]
fn empty_query_prefers_shorter_paths_then_discovery_order() {
    let store = candidates(&["long/path", "b", "aa", "a", "c"]);
    let mut filter = Filter::new();
    let generation = filter.generation();
    let step = filter.step(generation, &store, 16);
    assert!(matches!(
        step,
        FilterStep::Current(StepStats {
            processed: 5,
            results_changed: true,
            has_more: false
        })
    ));
    assert_eq!(ordinals(&filter), vec![1, 3, 4, 2, 0]);
    assert_eq!(filter.total_matches(), 5);
}

#[test]
fn query_orders_exact_then_consecutive_then_gapped_matches() {
    let store = candidates(&["a-b-c-x", "abcx", "abc"]);
    let mut filter = Filter::new();
    let generation = filter.set_query("abc");
    filter.step(generation, &store, 16);
    assert_eq!(ordinals(&filter), vec![2, 1, 0]);
    assert_eq!(filter.total_matches(), 3);
}

#[test]
fn top_results_are_capped_while_total_matches_keep_counting() {
    let mut store = Candidates::new();
    for index in 0..1500 {
        assert!(store.push(&format!("file-{index:04}")));
    }
    let mut filter = Filter::new();
    let generation = filter.generation();
    filter.step(generation, &store, 1500);
    assert_eq!(filter.total_matches(), 1500);
    assert_eq!(filter.results().len(), TOP_RESULTS);
    assert_eq!(filter.heap.len(), TOP_RESULTS);
    assert_eq!(ordinals(&filter), (0..TOP_RESULTS).collect::<Vec<_>>());
}

#[test]
fn better_late_candidate_replaces_the_worst_result() {
    let mut store = Candidates::new();
    for _ in 0..TOP_RESULTS {
        assert!(store.push("xxxxxxxxxx"));
    }
    assert!(store.push("a"));
    let mut filter = Filter::new();
    let generation = filter.generation();
    filter.step(generation, &store, TOP_RESULTS + 1);
    assert_eq!(filter.total_matches(), TOP_RESULTS + 1);
    assert_eq!(filter.results().len(), TOP_RESULTS);
    let expected = std::iter::once(TOP_RESULTS).chain(0..TOP_RESULTS - 1);
    assert_eq!(ordinals(&filter), expected.collect::<Vec<_>>());
}

#[test]
fn slice_continues_from_the_cached_cursor_as_candidates_arrive() {
    let mut store = candidates(&["a", "b"]);
    let mut filter = Filter::new();
    let generation = filter.generation();
    let first = filter.step(generation, &store, 1);
    assert_eq!(
        first,
        FilterStep::Current(StepStats {
            processed: 1,
            results_changed: true,
            has_more: true,
        })
    );
    assert_eq!(filter.total_matches(), 1);
    assert_eq!(filter.cursor(), 1);

    assert!(store.push("c"));
    let second = filter.step(generation, &store, 1);
    assert_eq!(
        second,
        FilterStep::Current(StepStats {
            processed: 1,
            results_changed: true,
            has_more: true,
        })
    );
    assert_eq!(filter.total_matches(), 2);
    assert_eq!(filter.cursor(), 2);

    let third = filter.step(generation, &store, 8);
    assert_eq!(
        third,
        FilterStep::Current(StepStats {
            processed: 1,
            results_changed: true,
            has_more: false,
        })
    );
    assert_eq!(filter.total_matches(), 3);
    assert_eq!(ordinals(&filter), vec![0, 1, 2]);
}

#[test]
fn partial_slice_publishes_only_processed_matches() {
    let store = candidates(&["a", "x", "a", "b"]);
    let mut filter = Filter::new();
    let generation = filter.set_query("a");
    let first = filter.step(generation, &store, 2);
    assert!(matches!(
        first,
        FilterStep::Current(StepStats {
            processed: 2,
            has_more: true,
            ..
        })
    ));
    assert_eq!(filter.total_matches(), 1);
    assert_eq!(ordinals(&filter), vec![0]);
    let second = filter.step(generation, &store, 2);
    assert!(matches!(
        second,
        FilterStep::Current(StepStats {
            processed: 2,
            has_more: false,
            ..
        })
    ));
    assert_eq!(filter.total_matches(), 2);
    assert_eq!(ordinals(&filter), vec![0, 2]);
}

#[test]
fn deferred_slice_keeps_prior_results_until_synced() {
    let store = candidates(&["aa", "b"]);
    let mut filter = Filter::new();
    let generation = filter.generation();
    assert!(matches!(
        filter.next_slice_deferred(generation, &store),
        FilterStep::Current(StepStats {
            results_changed: true,
            ..
        })
    ));
    assert!(filter.results().is_empty());
    filter.sync_results();
    assert_eq!(ordinals(&filter), vec![1, 0]);
}

#[test]
fn query_change_clears_results_and_invalidates_old_generations() {
    let store = candidates(&["ab", "ac", "b"]);
    let mut filter = Filter::new();
    let old_generation = filter.set_query("a");
    filter.step(old_generation, &store, 2);
    assert_eq!(ordinals(&filter), vec![0, 1]);

    let new_generation = filter.set_query("ac");
    assert_ne!(new_generation, old_generation);
    assert!(filter.results().is_empty());
    assert_eq!(filter.total_matches(), 0);
    assert_eq!(filter.cursor(), 0);
    assert!(!filter.accepts(old_generation));
    assert!(filter.visible_results(old_generation).is_none());

    assert_eq!(filter.step(old_generation, &store, 3), FilterStep::Stale);
    assert!(filter.results().is_empty());
    assert_eq!(filter.total_matches(), 0);
    assert_eq!(filter.cursor(), 0);

    filter.step(new_generation, &store, 3);
    assert_eq!(filter.total_matches(), 1);
    assert_eq!(ordinals(&filter), vec![1]);
    assert_eq!(
        filter
            .visible_results(new_generation)
            .map(|results| results.len()),
        Some(1)
    );
}

#[test]
fn stale_generation_stops_between_slices_without_consuming_candidates() {
    let store = candidates(&["a", "b", "aa"]);
    let mut filter = Filter::new();
    let old = filter.set_query("a");
    filter.step(old, &store, 1);
    assert_eq!(ordinals(&filter), vec![0]);
    assert_eq!(filter.cursor(), 1);

    let new = filter.set_query("a");
    assert_eq!(filter.step(old, &store, 2), FilterStep::Stale);
    assert_eq!(filter.cursor(), 0);
    assert!(filter.results().is_empty());
    assert!(filter.visible_results(old).is_none());

    filter.step(new, &store, 3);
    assert_eq!(ordinals(&filter), vec![0, 2]);
    assert_eq!(filter.total_matches(), 2);
    assert_eq!(filter.cursor(), 3);
}

#[test]
fn every_query_edit_increments_the_generation() {
    let mut filter = Filter::new();
    let first = filter.set_query("same");
    let second = filter.set_query("same");
    assert_eq!(second, first.wrapping_add(1));
    assert_eq!(filter.query(), "same");
}

#[test]
fn overlong_paths_still_match_with_worst_score() {
    let long_path = format!("a{}", "x".repeat(1024));
    let store = candidates(&[long_path.as_str(), "a"]);
    let mut filter = Filter::new();
    let generation = filter.set_query("a");
    filter.step(generation, &store, 2);
    assert_eq!(filter.total_matches(), 2);
    assert_eq!(ordinals(&filter), vec![1, 0]);
}
