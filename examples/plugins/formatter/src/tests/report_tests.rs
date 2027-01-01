use kawi_plugin_sdk::process_jobs::JobState;

use crate::report::{exit_failure, timeout, MAX_MESSAGE_BYTES};

#[test]
fn timeout_names_the_configured_duration() {
    assert_eq!(timeout(1500), "Formatter: rustfmt timed out after 1500 ms");
}

#[test]
fn exit_failure_reports_status_and_first_useful_stderr_line() {
    let message = exit_failure(
        JobState::Exited,
        Some(1),
        None,
        "\n  parse error  \nsecond line\n",
    );
    assert_eq!(
        message,
        "Formatter: rustfmt exited with status 1: parse error"
    );
}

#[test]
fn exit_failure_strips_control_characters_from_stderr() {
    let message = exit_failure(JobState::Exited, Some(1), None, "\x07parse\tline\x07\n");
    assert_eq!(
        message,
        "Formatter: rustfmt exited with status 1: parseline"
    );
}

#[test]
fn exit_failure_without_stderr_reports_only_the_status() {
    assert_eq!(
        exit_failure(JobState::Exited, Some(1), None, " \n\x07\n"),
        "Formatter: rustfmt exited with status 1"
    );
}

#[test]
fn exit_failure_reports_a_terminating_signal() {
    assert_eq!(
        exit_failure(JobState::Killed, None, Some(9), ""),
        "Formatter: rustfmt was terminated by signal 9"
    );
}

#[test]
fn exit_failure_bounds_long_stderr_on_a_character_boundary() {
    let stderr = "€".repeat(1000);
    let message = exit_failure(JobState::Exited, Some(1), None, &stderr);
    assert!(message.len() <= MAX_MESSAGE_BYTES);
    assert!(message.len() > 1000);
    assert!(message.ends_with('€'));
}
