use kawi_plugin::{HostPaths, HostRequestRecord};
use serde_json::{Map, Value};

use super::model::{RequestAssertion, RequestPattern};
use super::paths;

mod result;
pub use result::check_result;

struct ResolvedPattern {
    method: String,
    params: Option<Map<String, Value>>,
    denied: Option<bool>,
}

pub fn check_requests(
    assertion: &RequestAssertion,
    records: &[HostRequestRecord],
    paths: &HostPaths,
) -> Result<(), String> {
    let actual = records
        .iter()
        .filter(|record| !record.automatic)
        .collect::<Vec<_>>();
    if let Some(record) = actual.iter().find(|record| record.unexpected) {
        return Err(format!(
            "unexpected host request: {}",
            record_summary(record)
        ));
    }
    match assertion {
        RequestAssertion::Ordered(patterns) => check_ordered(patterns, &actual, paths),
        RequestAssertion::Unordered(patterns) => check_unordered(patterns, &actual, paths),
    }
}

fn check_ordered(
    patterns: &[RequestPattern],
    actual: &[&HostRequestRecord],
    paths: &HostPaths,
) -> Result<(), String> {
    let expected = resolve_patterns(patterns, paths);
    if expected.len() != actual.len() {
        return Err(format!(
            "expected {} request(s), got {}: expected [{}], actual [{}]",
            expected.len(),
            actual.len(),
            expected
                .iter()
                .map(|pattern| pattern.summary())
                .collect::<Vec<_>>()
                .join(", "),
            actual
                .iter()
                .map(|record| record_summary(record))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (index, (pattern, record)) in expected.iter().zip(actual).enumerate() {
        if !pattern_matches(pattern, record, paths) {
            return Err(format!(
                "request {index} mismatch: expected {}, got {}",
                pattern.summary(),
                record_summary(record)
            ));
        }
    }
    Ok(())
}

fn check_unordered(
    patterns: &[RequestPattern],
    actual: &[&HostRequestRecord],
    paths: &HostPaths,
) -> Result<(), String> {
    let expected = resolve_patterns(patterns, paths);
    if expected.len() != actual.len() {
        return Err(format!(
            "expected {} request(s), got {}: expected [{}], actual [{}]",
            expected.len(),
            actual.len(),
            expected
                .iter()
                .map(|pattern| pattern.summary())
                .collect::<Vec<_>>()
                .join(", "),
            actual
                .iter()
                .map(|record| record_summary(record))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let matching = maximum_matching(&expected, actual, paths);
    if matching.iter().all(Option::is_some) {
        return Ok(());
    }
    let unmatched = expected
        .iter()
        .enumerate()
        .filter(|(index, _)| matching[*index].is_none())
        .map(|(_, pattern)| pattern.summary())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "unordered requests did not match: unmatched expected [{unmatched}], actual [{}]",
        actual
            .iter()
            .map(|record| record_summary(record))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn maximum_matching(
    expected: &[ResolvedPattern],
    actual: &[&HostRequestRecord],
    paths: &HostPaths,
) -> Vec<Option<usize>> {
    let mut assigned = vec![None; actual.len()];
    for pattern_index in 0..expected.len() {
        let mut seen = vec![false; actual.len()];
        augment(
            pattern_index,
            expected,
            actual,
            paths,
            &mut seen,
            &mut assigned,
        );
    }
    let mut result = vec![None; expected.len()];
    for (actual_index, pattern_index) in assigned.into_iter().enumerate() {
        if let Some(pattern_index) = pattern_index {
            result[pattern_index] = Some(actual_index);
        }
    }
    result
}

fn augment(
    pattern_index: usize,
    expected: &[ResolvedPattern],
    actual: &[&HostRequestRecord],
    paths: &HostPaths,
    seen: &mut [bool],
    assigned: &mut [Option<usize>],
) -> bool {
    for actual_index in 0..actual.len() {
        if seen[actual_index]
            || !pattern_matches(&expected[pattern_index], actual[actual_index], paths)
        {
            continue;
        }
        seen[actual_index] = true;
        if assigned[actual_index].is_none()
            || augment(
                assigned[actual_index].unwrap_or(pattern_index),
                expected,
                actual,
                paths,
                seen,
                assigned,
            )
        {
            assigned[actual_index] = Some(pattern_index);
            return true;
        }
    }
    false
}

fn resolve_patterns(patterns: &[RequestPattern], paths: &HostPaths) -> Vec<ResolvedPattern> {
    patterns
        .iter()
        .map(|pattern| ResolvedPattern {
            method: pattern.method.clone(),
            params: pattern
                .params
                .as_ref()
                .map(|params| paths::resolve_object(params, paths)),
            denied: pattern.denied,
        })
        .collect()
}

fn pattern_matches(
    pattern: &ResolvedPattern,
    record: &HostRequestRecord,
    paths: &HostPaths,
) -> bool {
    if pattern.method != record.method {
        return false;
    }
    if let Some(denied) = pattern.denied {
        if record.denied != denied {
            return false;
        }
    }
    let Some(expected) = pattern.params.as_ref() else {
        return true;
    };
    let Some(actual) = record.params.as_object() else {
        return false;
    };
    let actual = paths::resolve_object(actual, paths);
    expected
        .iter()
        .all(|(key, value)| actual.get(key).is_some_and(|actual| actual == value))
}

impl ResolvedPattern {
    fn summary(&self) -> String {
        let mut summary = self.method.clone();
        if let Some(params) = self.params.as_ref() {
            summary.push(' ');
            summary.push_str(&Value::Object(params.clone()).to_string());
        }
        if let Some(denied) = self.denied {
            summary.push_str(&format!(" denied={denied}"));
        }
        summary
    }
}

fn record_summary(record: &HostRequestRecord) -> String {
    let mut summary = format!("{} {}", record.method, record.params);
    if record.denied {
        summary.push_str(" denied=true");
    }
    if record.unexpected {
        summary.push_str(" unexpected=true");
    }
    summary
}
