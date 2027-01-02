use serde_json::{json, Value};

use kawi_plugin::{OverlayCloseReason, PluginError};

use super::super::super::super::harness::ConformanceHost;
use super::support::{
    assert_buffer_opened, assert_no_methods, assert_no_update_after, assert_order, closed_event,
    count, enter_event, exited, exited_for, grep_output, lines, output, output_for, paste_event,
    requests, start_grep, start_grep_waiting, status, title, update_count, views, wait_for_update,
    wait_pending,
};

const TARGET_PATH: &str = "dir/a:b\nc.txt";
const TARGET_LINE: &str = "let café = 1;";
const SIMPLE_ROW: &str = "alpha.txt:2:1:alpha";

pub(super) fn grep_accept(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec!["fn alpha() {}".into(), TARGET_LINE.into()]));
    let request = start_grep_waiting(host, "café");
    assert_rg_opened(host, 0, "café");
    host.fuzzy_push_batch(vec![
        output(&grep_output(TARGET_PATH, 2, 5, TARGET_LINE), false),
        exited("exited", Some(0)),
    ]);
    let complete = wait_for_update(host, "grep complete", |params| {
        title(params) == "Grep: café"
            && status(params).contains("complete")
            && status(params).contains("1 matches")
            && lines(params) == ["dir/a:b\\x0Ac.txt:2:5:let café = 1;"]
    });
    assert_eq!(
        lines(&complete),
        ["dir/a:b\\x0Ac.txt:2:5:let café = 1;"],
        "grep row text"
    );
    let before_accept = update_count(host);
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before_accept);
    assert_eq!(count(host, "process.kill"), 0, "completed job kill count");
    assert_buffer_opened(host, "$WORKSPACE/dir/a:b\nc.txt");
    assert_eq!(
        requests(host, "buffer.get_lines")[0].params,
        json!({ "buffer": 2, "start_line": 1, "line_count": 1 }),
        "line validation request"
    );
    assert_order(
        host,
        &[
            "buffer.open",
            "buffer.get_lines",
            "window.list",
            "window.focus",
            "editor.set_cursor",
        ],
    );
    assert_eq!(
        requests(host, "editor.set_cursor")[0].params,
        json!({ "buffer": 2, "cursor": { "line": 1, "byte_column": 4 } }),
        "cursor placement"
    );
    assert_eq!(count(host, "ui.overlay_close"), 1, "overlay close count");
    assert_no_methods(host, &["ui.message"]);
    result
}

pub(super) fn grep_replace_query(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec!["new line".into()]));
    let request = start_grep_waiting(host, "old");
    assert_rg_opened(host, 0, "old");
    host.fuzzy_push_batch(vec![output(
        &grep_output("old.txt", 1, 1, "old line"),
        false,
    )]);
    wait_for_update(host, "old row", |params| {
        lines(params) == ["old.txt:1:1:old line"]
    });
    let before_paste = update_count(host);
    host.fuzzy_push_event(paste_event("new"));
    wait_for_update(host, "new query", |params| {
        title(params) == "Grep: oldnew" && lines(params).is_empty()
    });
    for view in &views(host)[before_paste..] {
        assert!(
            !lines(view).iter().any(|row| row == "old.txt:1:1:old line"),
            "stale grep row survived query edit"
        );
    }
    assert_eq!(count(host, "process.kill"), 1, "old search kill count");
    wait_pending(host, "process.poll");
    assert_rg_opened(host, 1, "oldnew");
    host.fuzzy_push_batch_to(
        2,
        vec![
            output_for(2, &grep_output("new.txt", 1, 1, "new line"), false),
            exited_for(2, "exited", Some(0)),
        ],
    );
    wait_for_update(host, "new complete", |params| {
        title(params) == "Grep: oldnew"
            && status(params).contains("complete")
            && lines(params) == ["new.txt:1:1:new line"]
    });
    host.fuzzy_push_event(enter_event());
    let result = host.wait_for_finished(request);
    assert_eq!(
        count(host, "process.kill"),
        1,
        "old search only killed once"
    );
    assert_buffer_opened(host, "$WORKSPACE/new.txt");
    assert_eq!(
        requests(host, "editor.set_cursor")[0].params,
        json!({ "buffer": 2, "cursor": { "line": 0, "byte_column": 0 } }),
        "replacement cursor"
    );
    result
}

pub(super) fn grep_no_matches(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_grep_waiting(host, "zzz");
    host.fuzzy_push_batch(vec![exited("exited", Some(1))]);
    wait_for_update(host, "exit one complete", |params| {
        status(params).contains("complete")
            && status(params).contains("0 matches")
            && lines(params).is_empty()
    });
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "process.kill"), 0, "finished job kill count");
    assert_no_methods(host, &["buffer.open", "buffer.get_lines"]);
    result
}

pub(super) fn grep_search_failed(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_grep_waiting(host, "(");
    host.fuzzy_push_batch(vec![exited("exited", Some(2))]);
    wait_for_update(host, "rg failure", |params| {
        status(params).contains("incomplete")
            && status(params).contains("search failed")
            && status(params).contains("status 2")
    });
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    let result = host.wait_for_finished(request);
    assert_no_methods(host, &["buffer.open", "buffer.get_lines"]);
    result
}

pub(super) fn grep_match_changed(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec![String::new(), "changed".into()]));
    run_accept_notice(host, "match changed")
}

pub(super) fn grep_match_missing(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec![String::new()]));
    run_accept_notice(host, "match missing")
}

pub(super) fn grep_read_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_completed_grep(host);
    host.fuzzy_push_event(enter_event());
    wait_for_update(host, "line read denied", |params| {
        status(params).contains("line read failed")
    });
    let reads = requests(host, "buffer.get_lines");
    assert_eq!(reads.len(), 1, "line read attempts");
    assert!(reads[0].denied, "buffer.get_lines was not denied");
    assert_no_methods(host, &["window.list", "window.focus", "editor.set_cursor"]);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    host.wait_for_finished(request)
}

pub(super) fn grep_control_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| script.set_lines(vec![String::new(), "alpha".into()]));
    let request = start_completed_grep(host);
    host.fuzzy_push_event(enter_event());
    wait_for_update(host, "cursor denied", |params| {
        status(params).contains("cursor failed")
    });
    let cursors = requests(host, "editor.set_cursor");
    assert_eq!(cursors.len(), 1, "cursor attempts");
    assert!(cursors[0].denied, "editor.set_cursor was not denied");
    assert_eq!(count(host, "window.focus"), 1, "focus before cursor");
    assert_eq!(count(host, "ui.overlay_close"), 0, "overlay stayed open");
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    host.wait_for_finished(request)
}

pub(super) fn grep_spawn_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    let request = start_grep(host);
    host.fuzzy_push_event(paste_event("alpha"));
    wait_for_update(host, "spawn denied", |params| {
        title(params) == "Grep: alpha"
            && status(params).contains("incomplete")
            && status(params).contains("search failed")
    });
    let opens = requests(host, "process.open");
    assert_eq!(opens.len(), 1, "spawn attempts");
    assert!(opens[0].denied, "process.open was not denied");
    assert_eq!(count(host, "process.poll"), 0, "poll after denied spawn");
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    host.wait_for_finished(request)
}

fn run_accept_notice(host: &ConformanceHost, expected: &str) -> Result<Value, PluginError> {
    let request = start_completed_grep(host);
    host.fuzzy_push_event(enter_event());
    let notice = wait_for_update(host, "accept notice", |params| {
        status(params).contains(expected)
    });
    assert_eq!(lines(&notice), [SIMPLE_ROW], "row after accept notice");
    assert_eq!(count(host, "buffer.open"), 1, "buffer.open count");
    assert_eq!(count(host, "buffer.get_lines"), 1, "validation count");
    assert_no_methods(host, &["window.list", "window.focus", "editor.set_cursor"]);
    host.fuzzy_push_event(closed_event(OverlayCloseReason::Escape));
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "process.kill"), 0, "completed job kill count");
    result
}

fn start_completed_grep(host: &ConformanceHost) -> u64 {
    let request = start_grep_waiting(host, "alpha");
    host.fuzzy_push_batch(vec![
        output(&grep_output("alpha.txt", 2, 1, "alpha"), false),
        exited("exited", Some(0)),
    ]);
    wait_for_update(host, "grep complete", |params| {
        status(params).contains("complete") && lines(params) == [SIMPLE_ROW]
    });
    request
}

fn assert_rg_opened(host: &ConformanceHost, index: usize, pattern: &str) {
    let opens = requests(host, "process.open");
    assert!(
        opens[index].responded && !opens[index].denied,
        "rg open not accepted"
    );
    assert_eq!(
        opens[index].params,
        json!({
            "command": "rg",
            "args": [
                "--null",
                "--line-number",
                "--column",
                "--no-heading",
                "--color",
                "never",
                "--with-filename",
                "--field-match-separator=\\x00",
                "--",
                pattern,
            ],
            "cwd": "$WORKSPACE",
            "env": {},
            "stdin": "null",
        }),
        "rg open params"
    );
}
