use serde_json::{json, Value};

use kawi_plugin::{Capability, PluginError};

use super::super::super::harness::{ConformanceHost, HostRequestRecord};
use super::super::super::scenario::{Scenario, SurroundAction};

pub(crate) fn run_surround(
    host: &ConformanceHost,
    scenario: &Scenario,
    action: SurroundAction,
) -> Result<Value, PluginError> {
    host.activate_ready();
    revoke_denied_capability(host, scenario, action);
    host.invoke("add", json!(["("]))
}

fn revoke_denied_capability(host: &ConformanceHost, scenario: &Scenario, action: SurroundAction) {
    let denied = match action {
        SurroundAction::ControlDenied => Some(Capability::EditorControl),
        SurroundAction::WriteDenied => Some(Capability::EditorWrite),
        _ => None,
    };
    let Some(denied) = denied else {
        return;
    };
    let grants = scenario
        .grants
        .iter()
        .copied()
        .filter(|capability| *capability != denied)
        .collect::<Vec<_>>();
    host.set_grants(&grants);
}

pub(crate) fn assert_surround_flow(
    host: &ConformanceHost,
    action: SurroundAction,
    result: &Result<Value, PluginError>,
) -> Result<(), String> {
    let observation = host.observation();
    let requests = session_requests(&observation.host_requests);
    let methods = requests
        .iter()
        .map(|request| request.method.as_str())
        .collect::<Vec<_>>();
    let expected_methods = expected_methods(action);
    if methods.as_slice() != expected_methods {
        return Err(format!(
            "expected surround calls {expected_methods:?}, observed {methods:?}"
        ));
    }
    let expected_applied = usize::from(matches!(
        action,
        SurroundAction::AddNormal
            | SurroundAction::ReversedSelectionRestore
            | SurroundAction::RestoreSelectionFailed
    ));
    if observation.applied_edits != expected_applied {
        return Err(format!(
            "expected {expected_applied} applied edits, observed {}",
            observation.applied_edits
        ));
    }
    assert_initial_reads(&requests)?;
    if methods.contains(&"editor.apply_edit") {
        assert_apply_request(&requests)?;
    }
    if methods.contains(&"editor.set_cursor") {
        assert_probe_request(&requests)?;
    }
    match action {
        SurroundAction::AddNormal => assert_cursor_restore(&requests)?,
        SurroundAction::ReversedSelectionRestore => assert_selection_restore(&requests)?,
        SurroundAction::RestoreSelectionFailed => {
            assert_selection_restore(&requests)?;
            assert_partial_failure(result)?;
        }
        SurroundAction::ControlDenied => assert_denied(&requests, "editor.set_cursor")?,
        SurroundAction::WriteDenied => {
            assert_allowed(&requests, "editor.set_cursor")?;
            assert_denied(&requests, "editor.apply_edit")?;
        }
        SurroundAction::StaleLineRevision
        | SurroundAction::MismatchedLineBuffer
        | SurroundAction::MismatchedLineStart
        | SurroundAction::ApplyStale
        | SurroundAction::ApplyInvalidPosition => {}
    }
    Ok(())
}

fn expected_methods(action: SurroundAction) -> &'static [&'static str] {
    match action {
        SurroundAction::AddNormal => &[
            "editor.get_state",
            "editor.get_lines",
            "editor.set_cursor",
            "editor.apply_edit",
            "editor.set_cursor",
        ],
        SurroundAction::ReversedSelectionRestore | SurroundAction::RestoreSelectionFailed => &[
            "editor.get_state",
            "editor.get_lines",
            "editor.set_cursor",
            "editor.apply_edit",
            "editor.set_selection",
        ],
        SurroundAction::StaleLineRevision
        | SurroundAction::MismatchedLineBuffer
        | SurroundAction::MismatchedLineStart => &["editor.get_state", "editor.get_lines"],
        SurroundAction::ControlDenied => {
            &["editor.get_state", "editor.get_lines", "editor.set_cursor"]
        }
        SurroundAction::WriteDenied
        | SurroundAction::ApplyStale
        | SurroundAction::ApplyInvalidPosition => &[
            "editor.get_state",
            "editor.get_lines",
            "editor.set_cursor",
            "editor.apply_edit",
        ],
    }
}

fn session_requests(requests: &[HostRequestRecord]) -> Vec<&HostRequestRecord> {
    requests
        .iter()
        .filter(|request| !matches!(request.method.as_str(), "command.register" | "keymap.set"))
        .collect()
}

fn assert_initial_reads(requests: &[&HostRequestRecord]) -> Result<(), String> {
    let state = request(requests, "editor.get_state");
    let state_params = json!({ "include_text": false });
    if state.params != state_params {
        return Err(format!(
            "expected state request {state_params}, observed {}",
            state.params
        ));
    }
    let lines = request(requests, "editor.get_lines");
    let lines_params = json!({ "start_line": 0, "line_count": 1 });
    if lines.params != lines_params {
        return Err(format!(
            "expected line request {lines_params}, observed {}",
            lines.params
        ));
    }
    Ok(())
}

fn assert_apply_request(requests: &[&HostRequestRecord]) -> Result<(), String> {
    let apply = request(requests, "editor.apply_edit");
    let expected = json!({
        "buffer": 1,
        "revision": 7,
        "edits": [
            {
                "start": { "line": 0, "byte_column": 0 },
                "end": { "line": 0, "byte_column": 0 },
                "text": "(",
            },
            {
                "start": { "line": 0, "byte_column": 3 },
                "end": { "line": 0, "byte_column": 3 },
                "text": ")",
            },
        ],
    });
    if apply.params != expected {
        return Err(format!("unexpected apply_edit request: {}", apply.params));
    }
    Ok(())
}

fn assert_probe_request(requests: &[&HostRequestRecord]) -> Result<(), String> {
    assert_cursor_request(requests, "probe", 0)
}

fn assert_cursor_restore(requests: &[&HostRequestRecord]) -> Result<(), String> {
    assert_cursor_request(requests, "restore", 1)
}

fn assert_cursor_request(
    requests: &[&HostRequestRecord],
    which: &str,
    index: usize,
) -> Result<(), String> {
    let cursor = requests
        .iter()
        .filter(|request| request.method == "editor.set_cursor")
        .nth(index)
        .ok_or_else(|| format!("missing {which} cursor request"))?;
    let expected = json!({
        "buffer": 1,
        "cursor": { "line": 0, "byte_column": index },
    });
    if cursor.params != expected {
        return Err(format!(
            "unexpected {which} cursor request: {}",
            cursor.params
        ));
    }
    Ok(())
}

fn assert_selection_restore(requests: &[&HostRequestRecord]) -> Result<(), String> {
    let selection = request(requests, "editor.set_selection");
    let expected = json!({
        "buffer": 1,
        "selection": {
            "start": { "line": 0, "byte_column": 3 },
            "end": { "line": 0, "byte_column": 1 },
        },
    });
    if selection.params != expected {
        return Err(format!(
            "unexpected set_selection request: {}",
            selection.params
        ));
    }
    Ok(())
}

fn assert_denied(requests: &[&HostRequestRecord], method: &str) -> Result<(), String> {
    let request = request(requests, method);
    if !request.denied || !request.responded {
        return Err(format!("{method} was not denied by the host"));
    }
    Ok(())
}

fn assert_allowed(requests: &[&HostRequestRecord], method: &str) -> Result<(), String> {
    let request = request(requests, method);
    if request.denied || !request.responded {
        return Err(format!("{method} was not allowed by the host"));
    }
    Ok(())
}

fn assert_partial_failure(result: &Result<Value, PluginError>) -> Result<(), String> {
    let error = result
        .as_ref()
        .err()
        .ok_or_else(|| "restore failure returned success".to_string())?;
    let message = error.to_string();
    if !message.contains("Surround: applied, but restoration failed") {
        return Err(format!("unexpected restore failure error: {message}"));
    }
    Ok(())
}

fn request<'a>(requests: &'a [&'a HostRequestRecord], method: &str) -> &'a HostRequestRecord {
    requests
        .iter()
        .find(|request| request.method == method)
        .unwrap_or_else(|| panic!("missing {method} request"))
}
