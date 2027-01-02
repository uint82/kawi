use serde_json::{json, Value};

use kawi_plugin::{Key, KeyModifier, OverlayCloseReason, OverlayEvent, OverlayKeyEvent};

use super::super::super::super::harness::{ConformanceHost, HostRequestRecord};

pub(super) fn output(data: &str, truncated: bool) -> Value {
    output_for(1, data, truncated)
}

pub(super) fn output_for(job: u64, data: &str, truncated: bool) -> Value {
    json!({
        "event": "job_output",
        "payload": {
            "job": job,
            "stream": "stdout",
            "data": data,
            "truncated": truncated,
        },
    })
}

pub(super) fn exited(state: &str, exit_code: Option<i32>) -> Value {
    exited_for(1, state, exit_code)
}

pub(super) fn exited_for(job: u64, state: &str, exit_code: Option<i32>) -> Value {
    json!({
        "event": "job_exited",
        "payload": {
            "job": job,
            "state": state,
            "exit_code": exit_code,
            "signal": null,
        },
    })
}

pub(super) fn grep_output(path: &str, line: u32, column: u32, text: &str) -> String {
    format!("{path}\0{line}\0{column}\0{text}\n")
}

pub(super) fn paste_event(text: &str) -> Value {
    serde_json::to_value(OverlayEvent::Paste(text.to_string())).expect("paste event")
}

pub(super) fn closed_event(reason: OverlayCloseReason) -> Value {
    serde_json::to_value(OverlayEvent::Closed(reason)).expect("closed event")
}

pub(super) fn key_event(key: Key, modifiers: Vec<KeyModifier>) -> Value {
    serde_json::to_value(OverlayEvent::Key(OverlayKeyEvent {
        key,
        modifiers,
        text: None,
    }))
    .expect("key event")
}

pub(super) fn enter_event() -> Value {
    key_event(Key::Enter, Vec::new())
}

pub(super) fn escape_event() -> Value {
    key_event(Key::Escape, Vec::new())
}

pub(super) fn start_waiting(host: &ConformanceHost) -> u64 {
    let request = host
        .start_invocation("find-files", json!(null))
        .expect("start fuzzy finder");
    wait_pending(host, "process.poll");
    wait_pending(host, "ui.overlay_wait");
    request
}

pub(super) fn start_grep(host: &ConformanceHost) -> u64 {
    let request = host
        .start_invocation("live-grep", json!(null))
        .expect("start live grep");
    wait_pending(host, "ui.overlay_wait");
    assert_eq!(count(host, "process.open"), 0, "empty query spawned rg");
    request
}

pub(super) fn start_grep_waiting(host: &ConformanceHost, query: &str) -> u64 {
    let request = start_grep(host);
    host.fuzzy_push_event(paste_event(query));
    wait_pending(host, "process.poll");
    wait_pending(host, "ui.overlay_wait");
    request
}

pub(super) fn wait_pending(host: &ConformanceHost, method: &str) {
    let found = host.wait_until(|observation| {
        observation
            .host_requests
            .iter()
            .any(|request| request.method == method && request.deferred && !request.responded)
    });
    let observation = host.observation();
    assert!(
        found,
        "{}: {method} did not become pending; methods {:?}; logs {:?}",
        host.label(),
        observation
            .host_requests
            .iter()
            .map(|request| (
                &request.method,
                request.deferred,
                request.responded,
                request.denied
            ))
            .collect::<Vec<_>>(),
        observation.logs
    );
}

pub(super) fn wait_for_update<F>(host: &ConformanceHost, what: &str, matches: F) -> Value
where
    F: Fn(&Value) -> bool,
{
    let found = host.wait_until(|observation| {
        effective_views(&observation.host_requests)
            .iter()
            .any(&matches)
    });
    assert!(
        found,
        "{}: no overlay update matched {what}; updates {:?}",
        host.label(),
        views(host)
    );
    views(host)
        .into_iter()
        .find(|view| matches(view))
        .expect("matched update")
}

fn effective_views(requests: &[HostRequestRecord]) -> Vec<Value> {
    let mut current = json!({
        "title": "",
        "status": "",
        "lines": [],
    });
    let mut snapshots = Vec::new();
    for request in requests {
        if request.method != "ui.overlay_update" || !request.responded || request.denied {
            continue;
        }
        for field in ["title", "status"] {
            if let Some(value) = request.params[field].as_str() {
                current[field] = json!(value);
            }
        }
        if let Some(lines) = request.params["lines"].as_array() {
            current["lines"] = Value::Array(lines.clone());
        }
        snapshots.push(current.clone());
    }
    snapshots
}

pub(super) fn views(host: &ConformanceHost) -> Vec<Value> {
    effective_views(&host.observation().host_requests)
}

pub(super) fn update_count(host: &ConformanceHost) -> usize {
    views(host).len()
}

pub(super) fn title(params: &Value) -> &str {
    params["title"].as_str().unwrap_or_default()
}

pub(super) fn status(params: &Value) -> &str {
    params["status"].as_str().unwrap_or_default()
}

pub(super) fn lines(params: &Value) -> Vec<String> {
    params["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line["spans"][0]["text"].as_str())
        .map(str::to_string)
        .collect()
}

pub(super) fn requests(host: &ConformanceHost, method: &str) -> Vec<HostRequestRecord> {
    host.observation()
        .host_requests
        .into_iter()
        .filter(|request| request.method == method)
        .collect()
}

pub(super) fn count(host: &ConformanceHost, method: &str) -> usize {
    requests(host, method).len()
}

pub(super) fn assert_no_methods(host: &ConformanceHost, methods: &[&str]) {
    for method in methods {
        let seen = count(host, method);
        assert_eq!(seen, 0, "{}: unexpected {method} requests", host.label());
    }
}

pub(super) fn assert_order(host: &ConformanceHost, methods: &[&str]) {
    let observation = host.observation();
    let mut previous = None;
    for method in methods {
        let index = observation
            .host_requests
            .iter()
            .position(|request| request.method == *method)
            .unwrap_or_else(|| panic!("{}: missing {method}", host.label()));
        if let Some(previous) = previous {
            assert!(
                index > previous,
                "{}: {method} ran out of order",
                host.label()
            );
        }
        previous = Some(index);
    }
}

pub(super) fn assert_buffer_opened(host: &ConformanceHost, path: &str) {
    let opened = requests(host, "buffer.open");
    assert_eq!(opened.len(), 1, "{}: buffer.open count", host.label());
    assert_eq!(
        opened[0].params["path"],
        path,
        "{}: opened path",
        host.label()
    );
}

pub(super) fn assert_focus(host: &ConformanceHost) {
    assert_eq!(
        count(host, "window.list"),
        1,
        "{}: window.list count",
        host.label()
    );
    assert_eq!(
        count(host, "window.focus"),
        1,
        "{}: window.focus count",
        host.label()
    );
    assert_eq!(
        requests(host, "window.focus")[0].params,
        json!({ "window": 9 }),
        "{}: focused window",
        host.label()
    );
    assert_order(host, &["buffer.open", "window.list", "window.focus"]);
}

pub(super) fn assert_no_update_after(host: &ConformanceHost, expected: usize) {
    assert_eq!(
        update_count(host),
        expected,
        "{}: overlay updated after close",
        host.label()
    );
}
