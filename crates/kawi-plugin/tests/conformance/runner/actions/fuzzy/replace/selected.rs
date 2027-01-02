use serde_json::{json, Value};

use kawi_plugin::PluginError;

use super::super::super::super::super::harness::ConformanceHost;
use super::super::support::{
    assert_no_update_after, count, key_event, lines, requests, status, update_count,
    wait_for_update,
};
use super::support::{
    ctrl_key, edit_params, input_params, last_message, progress_updates, prompt_params,
    select_two_rows, start_completed, PROGRESS_TITLE, REPLACEMENT,
};
use kawi_plugin::Key;

pub(crate) fn replace_current(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement(REPLACEMENT);
    });
    let request = start_completed(host, "alpha", &[("alpha.txt", 1, 1, "alpha one")], false);
    let before = update_count(host);
    host.fuzzy_push_event(ctrl_key('r'));
    let result = host.wait_for_finished(request);
    assert_no_update_after(host, before);
    assert_eq!(count(host, "ui.overlay_close"), 1, "overlay close count");
    assert_eq!(count(host, "ui.confirm"), 0, "single replace confirmed");
    assert_eq!(prompt_params(host)[0], input_params(), "input prompt");
    assert_eq!(
        requests(host, "ui.progress_start")[0].params,
        json!({ "title": PROGRESS_TITLE, "message": null, "fraction": 0.0 }),
        "progress start"
    );
    assert_eq!(progress_updates(host)[0]["message"], "alpha.txt (1/1)");
    assert_eq!(
        requests(host, "buffer.apply_edit")[0].params,
        edit_params(2, 1, 0, 0, 5, REPLACEMENT),
        "current match edit"
    );
    assert_eq!(last_message(host), "Replaced 1 match in 1 file: alpha.txt");
    result
}

pub(crate) fn replace_marks(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into(), "alpha two".into()]);
        script.set_replacement("x");
    });
    let request = start_completed(
        host,
        "alpha",
        &[
            ("alpha.txt", 1, 1, "alpha one"),
            ("alpha.txt", 2, 1, "alpha two"),
        ],
        false,
    );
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
    let marked = wait_for_update(host, "two marks", |params| {
        lines(params)
            .iter()
            .filter(|line| line.starts_with("* "))
            .count()
            == 2
            && status(params).contains("2 marked")
    });
    assert_eq!(lines(&marked)[0], "* alpha.txt:1:1:alpha one");
    assert_eq!(lines(&marked)[1], "* alpha.txt:2:1:alpha two");
    host.fuzzy_push_event(ctrl_key('r'));
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "buffer.open"), 1, "one file opened");
    assert_eq!(count(host, "buffer.get_lines"), 2, "line reads");
    let edits = requests(host, "buffer.apply_edit");
    assert_eq!(edits.len(), 1, "one edit batch per file");
    assert_eq!(
        edits[0].params["edits"],
        json!([
            { "start": { "line": 0, "byte_column": 0 }, "end": { "line": 0, "byte_column": 5 }, "text": "x" },
            { "start": { "line": 1, "byte_column": 0 }, "end": { "line": 1, "byte_column": 5 }, "text": "x" },
        ])
    );
    assert_eq!(
        last_message(host),
        "Replaced 2 matches in 1 file: alpha.txt"
    );
    result
}

pub(crate) fn replace_overlap(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["aaa".into()]);
        script.set_replacement("x");
    });
    let request = start_completed(
        host,
        "aa",
        &[("alpha.txt", 1, 1, "aaa"), ("alpha.txt", 1, 2, "aaa")],
        false,
    );
    select_two_rows(host);
    host.fuzzy_push_event(ctrl_key('r'));
    let result = host.wait_for_finished(request);
    assert_eq!(count(host, "buffer.apply_edit"), 0, "overlap edit applied");
    assert_eq!(
        last_message(host),
        "No matches replaced; 1 file failed: alpha.txt (overlapping matches)"
    );
    result
}

pub(crate) fn replace_denied(host: &ConformanceHost) -> Result<Value, PluginError> {
    host.fuzzy_with(|script| {
        script.set_lines(vec!["alpha one".into()]);
        script.set_replacement("x");
    });
    let request = start_completed(host, "alpha", &[("alpha.txt", 1, 1, "alpha one")], false);
    host.fuzzy_push_event(ctrl_key('r'));
    let result = host.wait_for_finished(request);
    let opened = requests(host, "buffer.open");
    assert_eq!(opened.len(), 1, "open attempts");
    assert!(opened[0].denied, "open was not denied");
    assert_eq!(
        count(host, "buffer.apply_edit"),
        0,
        "edit after denied open"
    );
    assert_eq!(
        last_message(host),
        "No matches replaced; 1 file failed: alpha.txt (open failed: capability denied: editor.buffers.write)"
    );
    result
}
