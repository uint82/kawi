use serde_json::{json, Value};

use kawi_plugin::{Key, KeyModifier};

use super::super::super::super::super::harness::ConformanceHost;
use super::super::support::{
    exited, grep_output, key_event, lines, output, requests, start_grep_waiting, status,
    wait_for_update,
};

pub(super) type Record<'a> = (&'a str, u32, u32, &'a str);
pub(super) const REPLACEMENT: &str = "beta";
pub(super) const PROGRESS_TITLE: &str = "Replace";

pub(super) fn start_two_files(host: &ConformanceHost) -> u64 {
    let request = start_completed(
        host,
        "alpha",
        &[("a.txt", 1, 1, "alpha one"), ("b.txt", 1, 1, "alpha one")],
        false,
    );
    host.fuzzy_push_event(ctrl_key('a'));
    request
}

pub(super) fn start_completed(
    host: &ConformanceHost,
    query: &str,
    records: &[Record<'_>],
    truncated: bool,
) -> u64 {
    let request = start_grep_waiting(host, query);
    let data = records
        .iter()
        .map(|(path, line, column, text)| grep_output(path, *line, *column, text))
        .collect::<String>();
    host.fuzzy_push_batch(vec![output(&data, truncated), exited("exited", Some(0))]);
    wait_for_update(host, "grep complete", |params| {
        status(params).contains("complete") && !lines(params).is_empty()
    });
    request
}

pub(super) fn select_two_rows(host: &ConformanceHost) {
    host.fuzzy_push_event(key_event(Key::Tab, Vec::new()));
    wait_for_update(host, "first mark", |params| {
        lines(params)
            .iter()
            .filter(|line| line.starts_with("* "))
            .count()
            == 1
    });
    host.fuzzy_push_event(key_event(Key::Down, Vec::new()));
    host.fuzzy_push_event(key_event(Key::Tab, Vec::new()));
    wait_for_update(host, "two marks", |params| {
        lines(params)
            .iter()
            .filter(|line| line.starts_with("* "))
            .count()
            == 2
    });
}

pub(super) fn ctrl_key(character: char) -> Value {
    key_event(Key::Character(character), vec![KeyModifier::Control])
}

pub(super) fn input_params() -> Value {
    json!({
        "title": "Replace with",
        "placeholder": "replacement",
        "value": null,
        "max_length": 1024,
    })
}

pub(super) fn prompt_params(host: &ConformanceHost) -> Vec<Value> {
    requests(host, "ui.input")
        .into_iter()
        .map(|request| request.params)
        .collect()
}

pub(super) fn progress_updates(host: &ConformanceHost) -> Vec<Value> {
    requests(host, "ui.progress_update")
        .into_iter()
        .map(|request| request.params)
        .collect()
}

pub(super) fn edit_params(
    buffer: u64,
    revision: u64,
    line: u64,
    start: u64,
    end: u64,
    text: &str,
) -> Value {
    json!({
        "buffer": buffer,
        "revision": revision,
        "edits": [{
            "start": { "line": line, "byte_column": start },
            "end": { "line": line, "byte_column": end },
            "text": text,
        }],
    })
}

pub(super) fn last_message(host: &ConformanceHost) -> String {
    requests(host, "ui.message")
        .last()
        .and_then(|request| request.params["message"].as_str())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn assert_no_replacement_hosts(host: &ConformanceHost) {
    for method in [
        "ui.input",
        "ui.confirm",
        "ui.progress_start",
        "ui.progress_update",
        "ui.progress_finish",
        "buffer.open",
        "buffer.apply_edit",
    ] {
        assert_eq!(count(host, method), 0, "unexpected {method}");
    }
}

pub(super) fn count(host: &ConformanceHost, method: &str) -> usize {
    requests(host, method).len()
}
