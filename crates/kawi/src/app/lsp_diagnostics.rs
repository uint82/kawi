use kawi_lsp::{Diagnostic, DiagnosticSeverity, DiagnosticsEvent, INITIAL_DOCUMENT_VERSION};
use kawi_tui::frame::{
    DiagnosticSeverity as UiSeverity, DiagnosticSpan, DiagnosticTag as UiDiagnosticTag,
};
use std::path::Path;

#[derive(Default)]
pub(super) struct DiagnosticVersion {
    version: i32,
    stale: bool,
}

impl DiagnosticVersion {
    pub(super) fn reset(&mut self) {
        self.version = INITIAL_DOCUMENT_VERSION;
        self.stale = false;
    }

    pub(super) fn advance(&mut self) {
        self.version = self.version.saturating_add(1);
        self.stale = false;
    }

    pub(super) fn invalidate(&mut self) {
        self.stale = true;
    }

    pub(super) fn apply(&self, event: &DiagnosticsEvent, path: &Path) -> bool {
        if self.stale || event.path != path {
            return false;
        }
        !event.version.is_some_and(|version| version != self.version)
    }
}

pub(super) fn spans_for(
    diagnostics: &[Diagnostic],
    window: &[String],
    rows: &[usize],
) -> Vec<DiagnosticSpan> {
    let mut spans = Vec::new();
    for diagnostic in diagnostics {
        collect_spans(&mut spans, diagnostic, window, rows);
    }
    spans
}

fn collect_spans(
    spans: &mut Vec<DiagnosticSpan>,
    diagnostic: &Diagnostic,
    window: &[String],
    rows: &[usize],
) {
    let start_line = usize::try_from(diagnostic.range.start.line).unwrap_or(usize::MAX);
    let end_line = usize::try_from(diagnostic.range.end.line).unwrap_or(usize::MAX);
    for (text, row) in window.iter().zip(rows.iter().copied()) {
        if row < start_line || row > end_line {
            continue;
        }
        let line_len = text.chars().count();
        let Some((start, end)) = columns(diagnostic, row, line_len) else {
            continue;
        };
        spans.push(DiagnosticSpan {
            row,
            start,
            end,
            severity: ui_severity(diagnostic.severity),
            tag: diagnostic_tag(&diagnostic.tags),
        });
    }
}

fn columns(diagnostic: &Diagnostic, row: usize, line_len: usize) -> Option<(usize, usize)> {
    let start_line = usize::try_from(diagnostic.range.start.line).unwrap_or(usize::MAX);
    let end_line = usize::try_from(diagnostic.range.end.line).unwrap_or(usize::MAX);
    let mut start = if row == start_line {
        usize::try_from(diagnostic.range.start.character).unwrap_or(usize::MAX)
    } else {
        0
    }
    .min(line_len);
    let mut end = if row == end_line {
        usize::try_from(diagnostic.range.end.character).unwrap_or(usize::MAX)
    } else {
        line_len
    }
    .min(line_len);
    if start == end && start_line == end_line && line_len > 0 {
        if start == line_len {
            start = start.saturating_sub(1);
        } else {
            end = start.saturating_add(1);
        }
    }
    (end > start).then_some((start, end))
}

fn diagnostic_tag(tags: &[kawi_lsp::DiagnosticTag]) -> Option<UiDiagnosticTag> {
    if tags.contains(&kawi_lsp::DiagnosticTag::Deprecated) {
        return Some(UiDiagnosticTag::Deprecated);
    }
    tags.contains(&kawi_lsp::DiagnosticTag::Unnecessary)
        .then_some(UiDiagnosticTag::Unnecessary)
}

pub(super) fn ui_severity(severity: DiagnosticSeverity) -> UiSeverity {
    match severity {
        DiagnosticSeverity::Error => UiSeverity::Error,
        DiagnosticSeverity::Warning => UiSeverity::Warning,
        DiagnosticSeverity::Information => UiSeverity::Information,
        DiagnosticSeverity::Hint => UiSeverity::Hint,
    }
}

#[cfg(test)]
mod tests;
