#![cfg(feature = "wasm")]

mod support;

use kawi_plugin::{
    Capability, InvocationContext, RpcError, ScriptReply, ScriptedHost, SettleOutcome,
};
use serde_json::{json, Value};
use support::*;

#[test]
fn a_malformed_manifest_error_names_the_manifest_path() {
    let dir = std::env::temp_dir().join(format!("kawi-scripted-manifest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.toml"), "name = [").unwrap();
    let canonical = dir.canonicalize().unwrap();
    let error = match ScriptedHost::builder(&canonical).start() {
        Ok(_) => panic!("malformed manifest should fail to load"),
        Err(error) => error,
    };
    let message = error.to_string();
    assert!(
        message.contains(&canonical.join("plugin.toml").display().to_string()),
        "{message}"
    );
    assert!(message.contains("TOML parse error"), "{message}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_held_request_settles_then_releases_with_a_reply() {
    let fixture = start(
        "editor-host.wasm",
        EDITOR_READ,
        Script(|method: &str, _: &Value| {
            (method == "editor.get_state").then_some(ScriptReply::Hold)
        }),
    );
    let request = fixture
        .host
        .start_invocation("read", json!([]), InvocationContext::redacted())
        .unwrap();
    assert_eq!(
        fixture.host.wait_until_settled(request, TIMEOUT),
        SettleOutcome::Waiting
    );
    assert!(fixture
        .host
        .respond_pending("editor.get_state", Ok(state_value())));
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_ok());
    let request = fixture
        .host
        .observation()
        .host_requests
        .into_iter()
        .find(|record| record.method == "editor.get_state")
        .unwrap();
    assert!(request.deferred && request.responded && !request.failed);
}

#[test]
fn a_ready_held_reply_releases_when_released() {
    let fixture = start(
        "editor-host.wasm",
        EDITOR_READ,
        Script(|method: &str, _: &Value| {
            (method == "editor.get_state").then_some(ScriptReply::HoldResult(Ok(state_value())))
        }),
    );
    let request = fixture
        .host
        .start_invocation("read", json!([]), InvocationContext::redacted())
        .unwrap();
    assert_eq!(
        fixture.host.wait_until_settled(request, TIMEOUT),
        SettleOutcome::Waiting
    );
    assert_eq!(fixture.host.release_ready_pending(), 1);
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_ok());
}

#[test]
fn job_output_and_exit_are_delivered_to_the_plugin() {
    let fixture = start("job-plugin.wasm", JOB_CAPABILITIES, jobs_responder());
    started_job(&fixture.host);
    let request = fixture
        .host
        .start_invocation(
            "drain",
            json!([JOB.to_string()]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let waiting = fixture.host.wait_until_settled(request, TIMEOUT);
    assert!(matches!(waiting, SettleOutcome::Waiting), "{waiting:?}");
    fixture
        .host
        .push_job_events(
            JOB,
            vec![
                json!({ "event": "job_output", "payload": { "job": JOB, "stream": "stdout", "data": "hello\\n", "truncated": false } }),
                json!({ "event": "job_exited", "payload": { "job": JOB, "state": "exited", "exit_code": 0, "signal": null } }),
            ],
        )
        .unwrap();
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_ok());
    let message = fixture
        .host
        .observation()
        .host_requests
        .into_iter()
        .rev()
        .find(|record| record.method == "ui.message")
        .unwrap();
    assert_eq!(
        message.params["message"],
        "out:hello\\n;exit:JobState::Exited:Some(0):None;"
    );
}

#[test]
fn kill_settles_a_running_job_with_its_exit() {
    let fixture = start("job-plugin.wasm", JOB_CAPABILITIES, jobs_responder());
    assert_eq!(
        invoke(&fixture.host, "kill", json!([])).unwrap(),
        Value::Null
    );
    let request = fixture
        .host
        .start_invocation(
            "drain",
            json!([JOB.to_string()]),
            InvocationContext::redacted(),
        )
        .unwrap();
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_ok());
    let observation = fixture.host.observation();
    let kill = observation
        .host_requests
        .iter()
        .find(|record| record.method == "process.kill")
        .unwrap();
    assert!(!kill.automatic && kill.responded && !kill.failed);
    let message = observation
        .host_requests
        .iter()
        .rev()
        .find(|record| record.method == "ui.message")
        .unwrap();
    assert_eq!(
        message.params["message"],
        "exit:JobState::Killed:None:None;"
    );
}

#[test]
fn a_queued_poll_error_fails_the_plugin_poll() {
    let fixture = start("job-plugin.wasm", JOB_CAPABILITIES, jobs_responder());
    fixture
        .host
        .queue_job_poll_error(JOB, RpcError::capability_denied("process.spawn", None));
    started_job(&fixture.host);
    let request = fixture
        .host
        .start_invocation(
            "drain",
            json!([JOB.to_string()]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let _ = fixture.host.wait_for_finished(request, TIMEOUT).unwrap();
    let observation = fixture.host.observation();
    let poll = observation
        .host_requests
        .iter()
        .find(|record| record.method == "process.poll")
        .unwrap();
    assert!(poll.responded && poll.failed && poll.automatic);
}

#[test]
fn a_denied_request_is_recorded_and_rejected() {
    let fixture = start(
        "editor-host.wasm",
        EDITOR_READ,
        Script(|_: &str, _: &Value| Some(ScriptReply::Respond(Ok(state_value())))),
    );
    wait_ready(&fixture.host);
    assert!(fixture
        .host
        .advertised_host_methods()
        .contains(&"editor.get_state"));
    fixture.host.revoke_all();
    assert!(!fixture
        .host
        .advertised_host_methods()
        .contains(&"editor.get_state"));
    let request = fixture
        .host
        .start_invocation("read", json!([]), InvocationContext::redacted())
        .unwrap();
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_err());
    let denied = fixture.host.observation().host_requests;
    let record = denied
        .iter()
        .find(|record| record.method == "editor.get_state")
        .unwrap();
    assert!(record.denied && record.responded && record.failed && !record.deferred);
    fixture.host.set_grants(&[Capability::EditorRead]);
    assert!(fixture
        .host
        .advertised_host_methods()
        .contains(&"editor.get_state"));
}

#[test]
fn an_unexpected_request_fails_and_is_recorded() {
    let fixture = start(
        "editor-host.wasm",
        EDITOR_READ,
        Script(|_: &str, _: &Value| None),
    );
    let request = fixture
        .host
        .start_invocation("read", json!([]), InvocationContext::redacted())
        .unwrap();
    assert!(fixture
        .host
        .wait_for_finished(request, TIMEOUT)
        .unwrap()
        .is_err());
    let record = fixture
        .host
        .observation()
        .host_requests
        .into_iter()
        .find(|record| record.method == "editor.get_state")
        .unwrap();
    assert!(record.unexpected && record.responded && record.failed && !record.denied);
}

#[test]
fn a_finished_invocation_reports_finished() {
    let fixture = start(
        "echo.wasm",
        "",
        Script(|_: &str, _: &Value| Some(ScriptReply::Respond(Ok(Value::Null)))),
    );
    let request = fixture
        .host
        .start_invocation("ping", json!([]), InvocationContext::redacted())
        .unwrap();
    assert_eq!(
        fixture.host.wait_until_settled(request, TIMEOUT),
        SettleOutcome::Finished(Ok(json!("pong")))
    );
}

#[test]
fn shutdown_removes_the_environment_and_ignores_repeat_calls() {
    let mut fixture = start(
        "editor-host.wasm",
        EDITOR_READ,
        Script(|method: &str, _: &Value| {
            (method == "editor.get_state").then_some(ScriptReply::Hold)
        }),
    );
    let request = fixture
        .host
        .start_invocation("read", json!([]), InvocationContext::redacted())
        .unwrap();
    assert_eq!(
        fixture.host.wait_until_settled(request, TIMEOUT),
        SettleOutcome::Waiting
    );
    let root = fixture.host.root().to_path_buf();
    fixture.host.shutdown();
    assert!(!root.exists());
    fixture.host.shutdown();
}
