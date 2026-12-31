use serde_json::json;

use kawi_plugin::{JobState, JobStream, ProcessJobEvent};

use super::super::model::Action;
use super::{one_step, step_error};

#[test]
fn job_output_shorthand_and_structured_forms_carry_job_ids() {
    let shorthand = one_step(json!({
        "job": 4,
        "output": { "stream": "stdout", "data": "hello\n", "truncated": false }
    }))
    .unwrap();
    match shorthand.action {
        Action::Job {
            job,
            event: ProcessJobEvent::Output(event),
        } => {
            assert_eq!(job, 4);
            assert_eq!(event.job, 4);
            assert_eq!(event.stream, JobStream::Stdout);
            assert_eq!(event.data, "hello\n");
            assert!(!event.truncated);
        }
        _ => panic!("expected job output"),
    }

    let structured = one_step(json!({
        "job": {
            "job": 7,
            "exit": { "state": "killed", "exit_code": null, "signal": 9 }
        }
    }))
    .unwrap();
    match structured.action {
        Action::Job {
            job,
            event: ProcessJobEvent::Exited(event),
        } => {
            assert_eq!(job, 7);
            assert_eq!(event.job, 7);
            assert_eq!(event.state, JobState::Killed);
            assert_eq!(event.exit_code, None);
            assert_eq!(event.signal, Some(9));
        }
        _ => panic!("expected job exit"),
    }
}

#[test]
fn job_rejects_nonterminal_states_and_ambiguous_events() {
    assert_eq!(
        step_error(json!({ "job": 1 })),
        "steps[0].job: expected exactly one of output or exit"
    );
    assert_eq!(
        step_error(json!({
            "job": 1,
            "output": { "stream": "stdout", "data": "", "truncated": false },
            "exit": { "state": "exited", "exit_code": 0, "signal": null }
        })),
        "steps[0].job: expected exactly one of output or exit"
    );
    assert_eq!(
        step_error(json!({
            "job": 1,
            "exit": { "state": "running", "exit_code": null, "signal": null }
        })),
        "steps[0].job.exit.state: running is not a terminal job state"
    );
    assert_eq!(
        step_error(json!({
            "job": 1,
            "output": { "stream": "stdin", "data": "", "truncated": false }
        })),
        "steps[0].job.output.stream: unknown stream: stdin"
    );
    assert_eq!(
        step_error(json!({
            "job": 1,
            "exit": { "state": "exited", "exit_code": 7000000000i64, "signal": null }
        })),
        "steps[0].job.exit.exit_code: integer out of range"
    );
    assert_eq!(
        step_error(json!({
            "job": 1,
            "output": { "stream": "stderr", "data": 3, "truncated": false }
        })),
        "steps[0].job.output.data: expected string"
    );
}
