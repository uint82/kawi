use serde_json::json;

use crate::support::{assert_failure, assert_success, Project, JOBS_BODY};

#[test]
fn a_foreground_job_streams_output_and_exits() {
    let project = Project::new("foreground-job");
    project.install("job-plugin.wasm", JOBS_BODY);
    project.write_case(
        "drain.json",
        &json!({
            "replies": {
                "process.open": [{ "ok": { "job": 7 } }],
                "ui.message": [{ "ok": null }, { "ok": null }]
            },
            "steps": [
                {
                    "invoke": "start",
                    "expect": { "ok": null },
                    "requests": [
                        "process.open",
                        { "method": "ui.message", "params": { "message": "7" } }
                    ]
                },
                {
                    "job": 7,
                    "output": { "stream": "stdout", "data": "hello\n", "truncated": false }
                },
                {
                    "job": 7,
                    "output": { "stream": "stderr", "data": "err\n", "truncated": false }
                },
                {
                    "job": 7,
                    "exit": { "state": "exited", "exit_code": 7, "signal": null }
                },
                {
                    "invoke": "drain",
                    "args": ["7"],
                    "expect": { "ok": null },
                    "requests": [{
                        "method": "ui.message",
                        "params": {
                            "message": "out:hello\n;err:err\n;exit:JobState::Exited:Some(7):None;"
                        }
                    }]
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/drain.json"), "{output}");
}

#[test]
fn a_background_job_callback_sends_the_drained_text() {
    let project = Project::new("background-job");
    project.install("job-plugin.wasm", JOBS_BODY);
    project.write_case(
        "background.json",
        &json!({
            "replies": {
                "process.open_background": [{ "ok": { "job": 7 } }],
                "ui.message": [{ "ok": null }, { "ok": null }]
            },
            "steps": [
                {
                    "invoke": "background",
                    "expect": { "ok": null },
                    "requests": [
                        "process.open_background",
                        { "method": "ui.message", "params": { "message": "7" } }
                    ]
                },
                {
                    "job": 7,
                    "output": { "stream": "stdout", "data": "bg\n", "truncated": false }
                },
                { "callback": { "process-job": { "job": 7 } }, "expect": "Queued" },
                {
                    "job": 7,
                    "exit": { "state": "exited", "exit_code": 0, "signal": null }
                },
                {
                    "callback": { "process-job": { "job": 7 } },
                    "expect": "Queued",
                    "requests": [{
                        "method": "ui.message",
                        "params": { "message": "bg:7:out:bg\n;exit:JobState::Exited:Some(0):None;" }
                    }]
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/background.json"), "{output}");
}

#[test]
fn a_background_job_kill_is_recorded_and_then_drained() {
    let project = Project::new("background-kill");
    project.install("job-plugin.wasm", JOBS_BODY);
    project.write_case(
        "kill.json",
        &json!({
            "replies": {
                "process.open_background": [{ "ok": { "job": 7 } }],
                "ui.message": [{ "ok": null }, { "ok": null }]
            },
            "steps": [
                {
                    "invoke": "background-kill",
                    "expect": { "ok": null },
                    "requests": [
                        "process.open_background",
                        { "method": "ui.message", "params": { "message": "7" } }
                    ]
                },
                {
                    "callback": { "process-job": { "job": 7 } },
                    "expect": "Queued",
                    "requests": [{
                        "method": "process.kill",
                        "params": { "job": 7 }
                    }]
                },
                {
                    "callback": { "process-job": { "job": 7 } },
                    "expect": "Queued",
                    "requests": [{
                        "method": "ui.message",
                        "params": { "message": "bg:7:exit:JobState::Killed:None:None;" }
                    }]
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/kill.json"), "{output}");
}

#[test]
fn an_unconsumed_job_event_fails_at_the_end_of_the_case() {
    let project = Project::new("leftover-job");
    project.install("job-plugin.wasm", JOBS_BODY);
    project.write_case(
        "leftover.json",
        &json!({
            "replies": {
                "process.open_background": [{ "ok": { "job": 7 } }],
                "ui.message": [{ "ok": null }]
            },
            "steps": [
                { "invoke": "background", "expect": { "ok": null } },
                {
                    "job": 7,
                    "output": { "stream": "stdout", "data": "left", "truncated": false }
                }
            ]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("end of case: unconsumed job events for job(s): 7"),
        "{output}"
    );
}
