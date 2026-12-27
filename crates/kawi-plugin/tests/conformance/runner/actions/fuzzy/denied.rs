use serde_json::Value;

use kawi_plugin::{OverlayCloseReason, PluginError, RpcError};

use super::super::super::super::harness::ConformanceHost;
use super::support::{
    assert_no_methods, assert_no_update_after, closed_event, count, enter_event, exited, lines,
    output, requests, start_waiting, status, update_count, wait_for_update,
};

pub(super) fn job_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_push_poll_error(RpcError::capability_denied("process.spawn", None));
    let result = host.invoke("find-files", Value::Null);
    let poll = requests(host, "process.poll");
    assert_eq!(poll.len(), 1, "poll request count");
    assert!(poll[0].responded, "poll failure not delivered");
    assert_eq!(count(host, "process.status"), 0, "status after poll denial");
    assert_eq!(count(host, "process.kill"), 0, "kill after poll denial");
    assert_no_methods(host, &["buffer.open", "window.list", "window.focus"]);
    assert_eq!(count(host, "ui.message"), 1, "failure message count");
    assert_eq!(count(host, "ui.overlay_close"), 1, "overlay close count");
    assert_eq!(
        count(host, "ui.overlay_update"),
        0,
        "updates after denied job"
    );
    result
}

pub(super) fn spawn_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let result = host.invoke("find-files", Value::Null);
    let opens = requests(host, "process.open");
    assert_eq!(opens.len(), 1, "spawn attempts");
    assert!(opens[0].denied, "process.open was not denied");
    assert_no_methods(
        host,
        &[
            "process.poll",
            "process.kill",
            "ui.overlay_open",
            "ui.overlay_wait",
            "ui.overlay_update",
            "ui.overlay_close",
            "buffer.open",
            "window.list",
            "window.focus",
        ],
    );
    let messages = requests(host, "ui.message");
    assert_eq!(messages.len(), 1, "denied spawn message count");
    assert_eq!(
        messages[0].params["message"], "Find Files: file listing failed",
        "denied spawn message"
    );
    result
}

pub(super) fn overlay_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let result = host.invoke("find-files", Value::Null);
    let opens = requests(host, "process.open");
    assert_eq!(opens.len(), 1, "spawn attempts before overlay denial");
    assert!(opens[0].responded && !opens[0].denied);
    let overlays = requests(host, "ui.overlay_open");
    assert_eq!(overlays.len(), 1, "overlay open attempts");
    assert!(overlays[0].denied, "ui.overlay_open was not denied");
    assert_eq!(
        count(host, "process.kill"),
        1,
        "job kill after overlay denial"
    );
    assert_eq!(count(host, "ui.message"), 1, "overlay failure message");
    assert_no_methods(
        host,
        &["process.poll", "ui.overlay_wait", "ui.overlay_update"],
    );
    result
}

pub(super) fn buffer_open_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_accepted(host);
    host.fuzzy_push_event(enter_event());
    let failed = wait_for_update(host, "open failed keeps row", |params| {
        status(params).contains("open failed") && lines(params) == ["alpha.txt"]
    });
    assert!(status(&failed).contains("open failed"), "open error notice");
    let buffer = requests(host, "buffer.open");
    assert_eq!(buffer.len(), 1, "buffer.open attempts");
    assert!(buffer[0].denied, "buffer.open was not denied");
    assert_no_methods(host, &["window.list", "window.focus"]);
    let before_close = update_count(host);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Command));
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_close);
    assert_eq!(count(host, "process.kill"), 0, "finished job kill count");
    result
}

pub(super) fn window_lookup_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_accepted(host);
    host.fuzzy_push_event(enter_event());
    let failed = wait_for_update(host, "window lookup failed keeps row", |params| {
        status(params).contains("window lookup failed") && lines(params) == ["alpha.txt"]
    });
    assert!(
        status(&failed).contains("window lookup failed"),
        "lookup notice"
    );
    assert_eq!(count(host, "buffer.open"), 1, "buffer.open count");
    let windows = requests(host, "window.list");
    assert_eq!(windows.len(), 1, "window.list attempts");
    assert!(windows[0].denied, "window.list was not denied");
    assert_eq!(count(host, "window.focus"), 0, "window.focus after denial");
    let before_close = update_count(host);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::FocusLost));
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_close);
    result
}

pub(super) fn focus_failed(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_fail_focus(true));
    let request = start_accepted(host);
    host.fuzzy_push_event(enter_event());
    let failed = wait_for_update(host, "focus failure keeps row", |params| {
        status(params).contains("focus failed") && lines(params) == ["alpha.txt"]
    });
    assert!(status(&failed).contains("focus failed"), "focus notice");
    assert_eq!(count(host, "buffer.open"), 1, "buffer.open count");
    assert_eq!(count(host, "window.list"), 1, "window.list count");
    assert_eq!(count(host, "window.focus"), 1, "window.focus attempts");
    let before_close = update_count(host);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Command));
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_close);
    result
}

fn start_accepted(host: &ConformanceHost) -> u64 {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![
        output("alpha.txt\0", false),
        exited("exited", Some(0)),
    ]);
    wait_for_update(host, "alpha complete", |params| {
        status(params).contains("complete") && lines(params) == ["alpha.txt"]
    });
    request
}
