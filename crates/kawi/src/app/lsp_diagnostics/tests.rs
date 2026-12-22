use super::*;
use crate::app::problems::{ProblemSeverity, Problems};
use kawi_lsp::{DiagnosticOrigin, DiagnosticPosition, DiagnosticRange};
use ropey::Rope;

fn diagnostic(start: (u32, u32), end: (u32, u32), message: &str) -> Diagnostic {
    Diagnostic {
        range: DiagnosticRange {
            start: DiagnosticPosition {
                line: start.0,
                character: start.1,
            },
            end: DiagnosticPosition {
                line: end.0,
                character: end.1,
            },
        },
        severity: DiagnosticSeverity::Error,
        message: message.to_string(),
        source: None,
        code: None,
        code_description: None,
        tags: Vec::new(),
        related: Vec::new(),
        data: None,
    }
}

fn event(path: &Path, version: Option<i32>, diagnostics: Vec<Diagnostic>) -> DiagnosticsEvent {
    event_from("fake", path, version, diagnostics)
}

fn event_from(
    server: &str,
    path: &Path,
    version: Option<i32>,
    diagnostics: Vec<Diagnostic>,
) -> DiagnosticsEvent {
    DiagnosticsEvent {
        server: server.to_string(),
        origin: DiagnosticOrigin::Push,
        identifier: None,
        path: path.to_path_buf(),
        version,
        diagnostics,
    }
}

fn event_from_pull(
    server: &str,
    identifier: Option<&str>,
    path: &Path,
    diagnostics: Vec<Diagnostic>,
) -> DiagnosticsEvent {
    let mut event = event_from(server, path, Some(1), diagnostics);
    event.origin = DiagnosticOrigin::Pull;
    event.identifier = identifier.map(str::to_string);
    event
}

#[test]
fn stale_and_foreign_diagnostics_are_ignored() {
    let path = Path::new("/tmp/lsp_diagnostic_state");
    let mut state = DiagnosticVersion::default();
    state.reset();
    assert!(state.apply(&event(path, Some(1), Vec::new()), path));
    assert!(!state.apply(&event(path, Some(0), Vec::new()), path));
    assert!(!state.apply(&event(Path::new("/tmp/other"), Some(1), Vec::new()), path));
    state.advance();
    assert!(!state.apply(&event(path, Some(1), Vec::new()), path));
    assert!(state.apply(&event(path, Some(2), Vec::new()), path));
}

#[test]
fn invalidating_diagnostics_clears_them_immediately() {
    let path = Path::new("/tmp/lsp_diagnostic_invalidate");
    let mut problems = Problems::default();
    problems.replace_lsp(event(
        path,
        Some(1),
        vec![diagnostic((0, 0), (0, 1), "one")],
    ));
    let old = Rope::from_str("value\n");
    let new = Rope::from_str("alue\n");
    problems.observe_editor(Some(path), 1, old.clone(), None);
    problems.observe_editor(Some(path), 2, new, Some(Vec::new()));
    let lines = vec!["alue".to_string()];
    assert!(problems
        .active_lsp_diagnostic_spans(path, &lines, &[0])
        .is_empty());
}

#[test]
fn invalidated_diagnostics_only_accept_the_next_version() {
    let path = Path::new("/tmp/lsp_diagnostic_invalidate_version");
    let mut state = DiagnosticVersion::default();
    state.reset();
    state.invalidate();
    assert!(!state.apply(&event(path, Some(1), Vec::new()), path));
    assert!(!state.apply(&event(path, None, Vec::new()), path));
    state.advance();
    assert!(state.apply(&event(path, Some(2), Vec::new()), path));
}

#[test]
fn resetting_after_invalidation_accepts_the_open_document_version() {
    let path = Path::new("/tmp/lsp_diagnostic_invalidate_reset");
    let mut state = DiagnosticVersion::default();
    state.reset();
    state.invalidate();
    state.reset();
    assert!(state.apply(&event(path, Some(1), Vec::new()), path));
}

#[test]
fn server_diagnostics_are_merged_and_removable() {
    let path = Path::new("/tmp/lsp_diagnostic_merge");
    let mut problems = Problems::default();
    problems.replace_lsp(event_from(
        "alpha",
        path,
        Some(1),
        vec![diagnostic((0, 0), (0, 1), "a")],
    ));
    problems.replace_lsp(event_from(
        "beta",
        path,
        Some(1),
        vec![diagnostic((1, 0), (1, 1), "b")],
    ));
    assert_eq!(problems.total(), 2);
    assert_eq!(problems.lsp_severity(path, 0), Some(ProblemSeverity::Error));
    assert_eq!(problems.lsp_severity(path, 1), Some(ProblemSeverity::Error));
    problems.clear_lsp_source("alpha");
    assert_eq!(problems.total(), 1);
    assert_eq!(problems.lsp_severity(path, 0), None);
    assert_eq!(problems.lsp_severity(path, 1), Some(ProblemSeverity::Error));
}

#[test]
fn push_and_pull_diagnostics_share_a_server_but_not_a_provider() {
    let path = Path::new("/tmp/lsp_diagnostic_provider");
    let mut problems = Problems::default();
    problems.replace_lsp(event_from(
        "rust-analyzer",
        path,
        Some(1),
        vec![diagnostic((0, 0), (0, 1), "push")],
    ));
    problems.replace_lsp(event_from_pull(
        "rust-analyzer",
        Some("rust-analyzer"),
        path,
        vec![diagnostic((1, 0), (1, 1), "pull")],
    ));
    assert_eq!(problems.total(), 2);
    problems.clear_lsp_source("rust-analyzer");
    assert_eq!(problems.total(), 0);
}

#[test]
fn push_and_pull_diagnostics_are_distinct_without_a_pull_identifier() {
    let path = Path::new("/tmp/lsp_diagnostic_origin");
    let mut problems = Problems::default();
    problems.replace_lsp(event_from(
        "server",
        path,
        Some(1),
        vec![diagnostic((0, 0), (0, 1), "push")],
    ));
    problems.replace_lsp(event_from_pull(
        "server",
        None,
        path,
        vec![diagnostic((1, 0), (1, 1), "pull")],
    ));
    assert_eq!(problems.total(), 2);
}

#[test]
fn spans_clip_to_visible_lines_and_extend_zero_width_diagnostics() {
    let diagnostics = vec![
        diagnostic((0, 1), (0, 1), "point"),
        diagnostic((0, 2), (2, 1), "multi"),
    ];
    let window = ["abcd".to_string(), String::new(), "ef".to_string()];
    let spans = spans_for(&diagnostics, &window, &[0, 1, 2]);
    assert!(spans.contains(&DiagnosticSpan {
        row: 0,
        start: 1,
        end: 2,
        severity: UiSeverity::Error,
        tag: None,
    }));
    assert!(spans.contains(&DiagnosticSpan {
        row: 0,
        start: 2,
        end: 4,
        severity: UiSeverity::Error,
        tag: None,
    }));
    assert!(spans.contains(&DiagnosticSpan {
        row: 2,
        start: 0,
        end: 1,
        severity: UiSeverity::Error,
        tag: None,
    }));
}

#[test]
fn tags_map_to_diagnostic_decorations() {
    let mut unnecessary = diagnostic((0, 0), (0, 1), "unused");
    unnecessary.tags = vec![kawi_lsp::DiagnosticTag::Unnecessary];
    let mut deprecated = diagnostic((1, 0), (1, 1), "deprecated");
    deprecated.tags = vec![
        kawi_lsp::DiagnosticTag::Unnecessary,
        kawi_lsp::DiagnosticTag::Deprecated,
    ];
    let spans = spans_for(
        &[unnecessary, deprecated],
        &["one".to_string(), "two".to_string()],
        &[0, 1],
    );
    assert_eq!(spans[0].tag, Some(UiDiagnosticTag::Unnecessary));
    assert_eq!(spans[1].tag, Some(UiDiagnosticTag::Deprecated));
}

#[test]
fn severity_at_prefers_the_most_urgent_diagnostic() {
    let path = Path::new("/tmp/lsp_diagnostic_severity");
    let mut problems = Problems::default();
    let mut error = diagnostic((3, 0), (3, 1), "error");
    error.severity = DiagnosticSeverity::Error;
    let mut warning = diagnostic((3, 2), (3, 3), "warning");
    warning.severity = DiagnosticSeverity::Warning;
    problems.replace_lsp(event(path, Some(1), vec![error, warning]));
    assert_eq!(problems.lsp_severity(path, 3), Some(ProblemSeverity::Error));
    assert_eq!(problems.lsp_severity(path, 4), None);
}
