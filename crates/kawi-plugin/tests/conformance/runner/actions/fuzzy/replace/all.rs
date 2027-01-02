use serde_json::{json, Value};

use kawi_plugin::{OverlayCloseReason, PluginError};

use super::super::super::super::super::harness::ConformanceHost;
use super::super::support::start_grep_waiting;
use super::super::support::{
    closed_event, count, exited, grep_output, output, requests, status, title, wait_for_update,
};
use super::support::{
    assert_no_replacement_hosts, ctrl_key, edit_params, last_message, progress_updates,
    start_completed, start_two_files, REPLACEMENT,
};

pub(crate) fn replace_all(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement(REPLACEMENT);
        script.set_confirm(true);
    });
    let request = start_two_files(host);
    let result = host.wait_for_finished(request);
    assert_eq!(
        requests(host, "ui.confirm")[0].params,
        json!({ "title": "Replace all matches", "message": "Replace 2 matches across 2 files?" })
    );
    assert_eq!(
        progress_updates(host)
            .iter()
            .map(|params| params["message"].clone())
            .collect::<Vec<_>>(),
        [json!("a.txt (1/2)"), json!("b.txt (2/2)")]
    );
    assert_eq!(
        requests(host, "buffer.open")
            .iter()
            .map(|request| request.params["path"].clone())
            .collect::<Vec<_>>(),
        [json!("$WORKSPACE/a.txt"), json!("$WORKSPACE/b.txt")]
    );
    let edits = requests(host, "buffer.apply_edit");
    assert_eq!(edits.len(), 2, "edit batches across files");
    assert_eq!(edits[0].params, edit_params(2, 1, 0, 0, 5, REPLACEMENT));
    assert_eq!(edits[1].params, edit_params(3, 1, 0, 0, 5, REPLACEMENT));
    assert_eq!(
        last_message(host),
        "Replaced 2 matches in 2 files: a.txt, b.txt"
    );
    result
}

pub(crate) fn replace_all_canceled(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement(REPLACEMENT);
        script.set_confirm(true);
        script.set_progress_cancel_at(2);
    });
    let request = start_two_files(host);
    let result = host.wait_for_finished(request);
    assert_eq!(requests(host, "buffer.open").len(), 1, "later file skipped");
    assert_eq!(
        requests(host, "buffer.apply_edit").len(),
        1,
        "cancelled edit"
    );
    assert_eq!(
        progress_updates(host).len(),
        2,
        "progress per attempted file"
    );
    assert_eq!(count(host, "ui.progress_finish"), 1, "progress finished");
    assert_eq!(
        last_message(host),
        "Replace canceled; replaced 1 match in 1 file: a.txt"
    );
    result
}

pub(crate) fn replace_all_partial(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement(REPLACEMENT);
        script.set_confirm(true);
        script.set_fail_apply_path("$WORKSPACE/b.txt");
    });
    let request = start_two_files(host);
    let result = host.wait_for_finished(request);
    let edits = requests(host, "buffer.apply_edit");
    assert_eq!(edits.len(), 2, "failed file not retried");
    assert!(!edits[0].failed, "first file applied");
    assert!(edits[1].failed, "second file rejected");
    assert_eq!(
        last_message(host),
        "Replaced 1 match in 1 file: a.txt; 1 file failed: b.txt (apply failed: stale buffer revision: expected 1, current 2)"
    );
    result
}

pub(crate) fn replace_all_incomplete(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_grep_waiting(host, "alpha");
    host.fuzzy_push_event(ctrl_key('a'));
    let notice = wait_for_update(host, "incomplete guard", |params| {
        status(params).contains("replace unavailable: search is not complete")
    });
    assert_eq!(title(&notice), "Grep: alpha");
    assert_no_replacement_hosts(host);
    assert_eq!(count(host, "ui.overlay_close"), 0, "overlay stayed open");
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    host.wait_for_finished(request)
}

pub(crate) fn replace_all_truncated(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec!["alpha one".into()]));
    let request = start_grep_waiting(host, "alpha");
    host.fuzzy_push_batch(vec![
        output(&grep_output("alpha.txt", 1, 1, "alpha one"), true),
        exited("exited", Some(0)),
    ]);
    wait_for_update(host, "truncated complete", |params| {
        status(params).contains("complete") && status(params).contains("truncated")
    });
    host.fuzzy_push_event(ctrl_key('a'));
    wait_for_update(host, "truncated guard", |params| {
        status(params).contains("replace unavailable: search results are truncated")
    });
    assert_no_replacement_hosts(host);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    host.wait_for_finished(request)
}

pub(crate) fn replace_duplicate(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement(REPLACEMENT);
        script.set_confirm(true);
    });
    let request = start_completed(
        host,
        "alpha",
        &[
            ("alpha.txt", 1, 1, "alpha one"),
            ("alpha.txt", 1, 1, "alpha one"),
        ],
        false,
    );
    host.fuzzy_push_event(ctrl_key('a'));
    let result = host.wait_for_finished(request);
    assert_eq!(
        requests(host, "ui.confirm")[0].params["message"],
        "Replace 1 match across 1 file?"
    );
    assert_eq!(
        requests(host, "buffer.apply_edit")[0].params["edits"],
        json!([
            { "start": { "line": 0, "byte_column": 0 }, "end": { "line": 0, "byte_column": 5 }, "text": REPLACEMENT }
        ])
    );
    assert_eq!(last_message(host), "Replaced 1 match in 1 file: alpha.txt");
    result
}
