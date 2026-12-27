use serde_json::Value;

use kawi_plugin::PluginError;

use super::super::super::super::harness::ConformanceHost;
use super::support::{
    assert_buffer_opened, assert_focus, assert_no_methods, assert_no_update_after, count,
    enter_event, exited, lines, output, paste_event, requests, start_waiting, status, title,
    update_count, views, wait_for_update, wait_pending,
};

pub(super) fn accept_focus(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![
        output("alpha.txt\0caf", false),
        output("é.txt\0beta", false),
    ]);
    let partial = wait_for_update(host, "first split batch", |params| {
        let rows = lines(params);
        status(params).contains("partial")
            && rows.iter().any(|row| row == "alpha.txt")
            && rows.iter().any(|row| row == "café.txt")
    });
    let first = lines(&partial);
    assert!(
        !first.iter().any(|row| row == "beta.txt"),
        "partial beta row"
    );

    host.fuzzy_push_batch(vec![output(".txt\0", false), exited("exited", Some(0))]);
    let complete = wait_for_update(host, "complete listing", |params| {
        status(params).contains("complete") && lines(params).len() == 3
    });
    assert!(status(&complete).contains("3 matches"), "complete status");
    assert!(status(&complete).contains("| complete"), "complete label");
    assert_eq!(count(host, "process.status"), 1, "status count");

    let before_paste = update_count(host);
    host.fuzzy_push_event(paste_event("café"));
    let filtered = wait_for_update(host, "filtered café row", |params| {
        title(params) == "Find Files: café" && lines(params) == ["café.txt"]
    });
    assert!(status(&filtered).contains("1 matches"), "filtered count");
    assert!(status(&filtered).contains("| complete"), "filtered state");
    let after_paste = views(host);
    for view in &after_paste[before_paste..] {
        assert_eq!(title(view), "Find Files: café");
        assert!(
            !lines(view)
                .iter()
                .any(|row| row == "alpha.txt" || row == "beta.txt"),
            "stale row after paste: {:?}",
            lines(view)
        );
    }

    let before_accept = update_count(host);
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_accept);
    assert_eq!(count(host, "process.kill"), 0, "completed job was killed");
    assert_buffer_opened(host, "$WORKSPACE/café.txt");
    assert_focus(host);
    assert_eq!(count(host, "ui.overlay_close"), 1, "overlay close count");
    assert_no_methods(host, &["ui.message"]);
    result
}

pub(super) fn pending_overlay_first(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_event(paste_event("beta"));
    wait_for_update(host, "beta query before listing", |params| {
        title(params) == "Find Files: beta"
    });
    let pending_polls = requests(host, "process.poll")
        .into_iter()
        .filter(|request| request.deferred && !request.responded)
        .count();
    assert_eq!(pending_polls, 1, "job poll was not still pending");

    host.fuzzy_push_batch(vec![
        output("alpha.txt\0beta.txt\0", false),
        exited("exited", Some(0)),
    ]);
    let complete = wait_for_update(host, "beta complete", |params| {
        status(params).contains("complete") && lines(params) == ["beta.txt"]
    });
    assert!(
        title(&complete) == "Find Files: beta",
        "title after listing"
    );
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "process.kill"), 0, "completed job kill count");
    assert_buffer_opened(host, "$WORKSPACE/beta.txt");
    assert_focus(host);
    result
}

pub(super) fn pending_job_first(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![
        output("alpha.txt\0", false),
        exited("exited", Some(0)),
    ]);
    wait_for_update(host, "alpha complete", |params| {
        status(params).contains("complete") && lines(params) == ["alpha.txt"]
    });
    let pending_poll = requests(host, "process.poll")
        .into_iter()
        .any(|request| request.deferred && !request.responded);
    assert!(!pending_poll, "job poll should have completed");
    let pending_wait = requests(host, "ui.overlay_wait")
        .into_iter()
        .any(|request| request.deferred && !request.responded);
    assert!(pending_wait, "overlay wait was not still pending");

    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "process.kill"), 0, "completed job kill count");
    assert_buffer_opened(host, "$WORKSPACE/alpha.txt");
    assert_focus(host);
    result
}

pub(super) fn stale_query_accept(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![output("alpha.txt\0", false)]);
    wait_for_update(host, "old alpha row", |params| {
        lines(params) == ["alpha.txt"]
    });
    wait_pending(host, "process.poll");

    let before_paste = update_count(host);
    host.fuzzy_push_event(paste_event("beta"));
    wait_for_update(host, "empty beta query", |params| {
        title(params) == "Find Files: beta" && lines(params).is_empty()
    });
    wait_pending(host, "ui.overlay_wait");
    let after_paste = views(host);
    for view in &after_paste[before_paste..] {
        assert_eq!(title(view), "Find Files: beta");
        assert!(
            !lines(view).iter().any(|row| row == "alpha.txt"),
            "stale alpha row survived query edit"
        );
    }

    host.fuzzy_push_batch(vec![output("beta.txt\0", false)]);
    wait_for_update(host, "beta row while listing", |params| {
        title(params) == "Find Files: beta" && lines(params) == ["beta.txt"]
    });
    let before_accept = update_count(host);
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_accept);
    assert_eq!(count(host, "process.kill"), 1, "running job kill count");
    assert_eq!(
        requests(host, "process.cancel").len(),
        1,
        "dropped stream cancellation count"
    );
    assert_buffer_opened(host, "$WORKSPACE/beta.txt");
    assert_focus(host);
    result
}

pub(super) fn job_failed_keeps_rows(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_waiting(host);
    host.fuzzy_push_batch(vec![
        output("alpha.txt\0", false),
        exited("failed", Some(1)),
    ]);
    let failed = wait_for_update(host, "failed listing keeps row", |params| {
        status(params).contains("incomplete")
            && status(params).contains("listing failed")
            && lines(params) == ["alpha.txt"]
    });
    assert!(lines(&failed) == ["alpha.txt"], "row lost after failure");
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "process.kill"), 0, "failed job kill count");
    assert_buffer_opened(host, "$WORKSPACE/alpha.txt");
    assert_focus(host);
    result
}
