use serde_json::Value;

use kawi_plugin::{OverlayCloseReason, PluginError};

use super::super::super::super::harness::ConformanceHost;
use super::super::super::super::scenario::FuzzyClose;
use super::support::{
    assert_no_methods, assert_no_update_after, closed_event, count, escape_event, exited, lines,
    output, start_waiting, status, update_count, wait_for_update, wait_pending,
};

pub(super) fn close_listing(
    host: &ConformanceHost,
    close: FuzzyClose,
) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![output("alpha.txt\0", false)]);
    wait_for_update(host, "alpha row", |params| {
        lines(params).iter().any(|row| row == "alpha.txt")
    });
    wait_pending(host, "process.poll");

    let before_close = update_count(host);
    match close {
        FuzzyClose::Escape => host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape)),
        FuzzyClose::Command => host.fuzzy_push_event(closed_event(OverlayCloseReason::Command)),
        FuzzyClose::FocusLost => host.fuzzy_push_event(closed_event(OverlayCloseReason::FocusLost)),
        FuzzyClose::Plugin => host.fuzzy_push_event(escape_event()),
    }
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_close);
    assert_eq!(count(host, "process.kill"), 1, "running job kill count");
    assert_eq!(
        count(host, "process.cancel"),
        1,
        "dropped stream cancellation count"
    );
    let expected_close = usize::from(close == FuzzyClose::Plugin);
    assert_eq!(
        count(host, "ui.overlay_close"),
        expected_close,
        "close call count"
    );
    assert_no_methods(
        host,
        &["ui.message", "buffer.open", "window.list", "window.focus"],
    );
    result
}

pub(super) fn truncated_listing(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![output("alpha.txt\0", true), exited("exited", Some(0))]);
    let complete = wait_for_update(host, "truncated complete", |params| {
        status(params).contains("complete")
            && status(params).contains("truncated")
            && lines(params) == ["alpha.txt"]
    });
    assert!(status(&complete).contains("truncated"), "warning missing");
    let before_close = update_count(host);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_close);
    assert_eq!(count(host, "process.kill"), 0, "finished job kill count");
    assert_eq!(
        count(host, "buffer.open"),
        0,
        "buffer.open after truncated listing"
    );
    result
}
