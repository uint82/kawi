use kawi_plugin_sdk::process_jobs::{JobOutput, JobState, JobStatus, JobStream};

use crate::job::{ActiveJob, Poll, MAX_OUTPUT_BYTES, MAX_STDERR_BYTES};

fn output(channel: JobStream, data: &str) -> JobOutput {
    JobOutput {
        job: 1,
        channel,
        data: data.to_string(),
        truncated: false,
    }
}

fn status(state: JobState, exit_code: Option<i32>, signal: Option<i32>) -> JobStatus {
    JobStatus {
        state,
        exit_code,
        signal,
    }
}

#[test]
fn returns_stdout_after_a_clean_exit() {
    let mut job = ActiveJob::for_test(1);
    job.collect_output(output(JobStream::Stdout, "fn main() {}\n"))
        .expect("within the output limit");
    assert_eq!(
        job.finish_status(status(JobState::Exited, Some(0), None)),
        Poll::Success("fn main() {}\n".to_string())
    );
}

#[test]
fn reports_stderr_for_a_failing_exit() {
    let mut job = ActiveJob::for_test(1);
    job.collect_output(output(JobStream::Stdout, "partial"))
        .expect("within the output limit");
    job.collect_output(output(JobStream::Stderr, "parse error\n"))
        .expect("within the output limit");
    assert_eq!(
        job.finish_status(status(JobState::Exited, Some(1), None)),
        Poll::Exit {
            state: JobState::Exited,
            exit_code: Some(1),
            signal: None,
            stderr: "parse error\n".to_string(),
        }
    );
}

#[test]
fn classifies_a_clean_exit_after_write_failure_as_input_failure() {
    let mut job = ActiveJob::for_test(1).with_write_failure();
    job.collect_output(output(JobStream::Stdout, "output"))
        .expect("within the output limit");
    assert_eq!(
        job.finish_status(status(JobState::Exited, Some(0), None)),
        Poll::InputFailed
    );
}

#[test]
fn reports_stderr_for_a_failing_exit_after_write_failure() {
    let mut job = ActiveJob::for_test(1).with_write_failure();
    job.collect_output(output(JobStream::Stderr, "input closed early\n"))
        .expect("within the output limit");
    assert_eq!(
        job.finish_status(status(JobState::Exited, Some(1), None)),
        Poll::Exit {
            state: JobState::Exited,
            exit_code: Some(1),
            signal: None,
            stderr: "input closed early\n".to_string(),
        }
    );
}

#[test]
fn reports_a_host_truncated_output_as_output_limit() {
    let mut job = ActiveJob::for_test(1);
    let mut truncated = output(JobStream::Stdout, "partial");
    truncated.truncated = true;
    assert_eq!(job.collect_output(truncated), Err(Poll::OutputLimit));
}

#[test]
fn rejects_output_past_the_combined_limit() {
    let mut job = ActiveJob::for_test(1);
    let too_large = "x".repeat(MAX_OUTPUT_BYTES + 1);
    assert_eq!(
        job.collect_output(output(JobStream::Stdout, &too_large)),
        Err(Poll::OutputLimit)
    );
}

#[test]
fn keeps_only_the_stderr_prefix_on_a_character_boundary() {
    let mut job = ActiveJob::for_test(1);
    let data = "é".repeat(MAX_STDERR_BYTES);
    job.collect_output(output(JobStream::Stderr, &data))
        .expect("within the output limit");
    let Poll::Exit { stderr, .. } = job.finish_status(status(JobState::Exited, Some(1), None))
    else {
        panic!("expected a failing exit");
    };
    assert!(stderr.len() <= MAX_STDERR_BYTES);
    assert!(stderr.ends_with('é'));
}

#[test]
fn treats_a_signal_as_a_failure_even_with_a_zero_exit_code() {
    let mut job = ActiveJob::for_test(1);
    assert_eq!(
        job.finish_status(status(JobState::Exited, Some(0), Some(15))),
        Poll::Exit {
            state: JobState::Exited,
            exit_code: Some(0),
            signal: Some(15),
            stderr: String::new(),
        }
    );
}
