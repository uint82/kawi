use kawi_plugin_sdk::types::{Position, State};

use crate::eligibility::{capture, check, Rejection};

mod apply_tests;
mod config_tests;
mod diff_tests;
mod job_tests;
mod report_tests;
mod state_tests;

const MAX_BUFFER_BYTES: usize = 1024 * 1024;

fn buffer() -> State {
    State {
        buffer: 1,
        revision: 1,
        path: Some("/repo/src/main.rs".to_string()),
        language: Some("rust".to_string()),
        mode: "normal".to_string(),
        cursor: Position {
            line: 0,
            byte_column: 0,
        },
        selection: None,
        text: Some("fn main() {}".to_string()),
        resolved_path: Some("/repo/src/main.rs".to_string()),
    }
}

#[test]
fn accepts_an_accessible_rust_buffer() {
    assert_eq!(check(&buffer(), |_| true), Ok(()));
}

#[test]
fn normalizes_the_resolved_path_before_checking_access() {
    let mut state = buffer();
    state.resolved_path = Some("//repo/src/./lib/../main.rs".to_string());
    let mut checked = None;
    let result = check(&state, |path| {
        checked = Some(path.to_string());
        true
    });
    assert_eq!(result, Ok(()));
    assert_eq!(checked.as_deref(), Some("/repo/src/main.rs"));
}

#[test]
fn rejects_a_buffer_that_is_not_rust() {
    let mut state = buffer();
    state.language = Some("python".to_string());
    assert_eq!(check(&state, |_| true), Err(Rejection::NotRust));
}

#[test]
fn rejects_a_scratch_buffer_without_a_path() {
    let mut state = buffer();
    state.path = None;
    state.resolved_path = None;
    assert_eq!(check(&state, |_| true), Err(Rejection::NoPath));
}

#[test]
fn rejects_relative_and_unusable_resolved_paths() {
    let mut relative = buffer();
    relative.resolved_path = Some("src/main.rs".to_string());
    assert_eq!(check(&relative, |_| true), Err(Rejection::UnresolvedPath));

    let mut relative_only = buffer();
    relative_only.path = Some("src/main.rs".to_string());
    relative_only.resolved_path = None;
    assert_eq!(
        check(&relative_only, |_| true),
        Err(Rejection::UnresolvedPath)
    );

    let mut unusable = buffer();
    unusable.resolved_path = Some("/repo/src/main.rs\0".to_string());
    assert_eq!(check(&unusable, |_| true), Err(Rejection::UnresolvedPath));
}

#[test]
fn rejects_paths_that_metadata_cannot_reach() {
    assert_eq!(
        check(&buffer(), |_| false),
        Err(Rejection::NotWorkspaceFile)
    );
}

#[test]
fn rejects_a_buffer_without_text() {
    let mut state = buffer();
    state.text = None;
    assert_eq!(check(&state, |_| true), Err(Rejection::MissingText));
}

#[test]
fn accepts_a_buffer_at_the_input_limit() {
    let mut state = buffer();
    state.text = Some("x".repeat(MAX_BUFFER_BYTES));
    assert_eq!(check(&state, |_| true), Ok(()));
}

#[test]
fn rejects_a_buffer_over_the_input_limit() {
    let mut state = buffer();
    state.text = Some("x".repeat(MAX_BUFFER_BYTES + 1));
    assert_eq!(check(&state, |_| true), Err(Rejection::TooLarge));
}

#[test]
fn rejection_messages_name_the_failed_condition() {
    for (rejection, message) in [
        (Rejection::NoActiveBuffer, "Formatter: no active buffer"),
        (Rejection::NotRust, "Formatter: buffer is not Rust"),
        (Rejection::NoPath, "Formatter: buffer has no file path"),
        (
            Rejection::UnresolvedPath,
            "Formatter: buffer path is not absolute",
        ),
        (
            Rejection::NotWorkspaceFile,
            "Formatter: buffer path is not an accessible workspace file",
        ),
        (
            Rejection::MissingText,
            "Formatter: buffer text is unavailable",
        ),
        (
            Rejection::TooLarge,
            "Formatter: buffer exceeds the formatter input limit",
        ),
    ] {
        assert_eq!(rejection.message(), message);
    }
}

#[test]
fn captures_the_buffer_revision_and_text_for_a_request() {
    let snapshot = capture(buffer(), |_| true).expect("eligible buffer");
    assert_eq!(snapshot.buffer, 1);
    assert_eq!(snapshot.revision, 1);
    assert_eq!(snapshot.text, "fn main() {}");
}
