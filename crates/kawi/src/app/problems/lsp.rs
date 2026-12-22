use kawi_lsp::{CursorPosition, Diagnostic, DiagnosticPosition};
use kawi_tui::frame::DiagnosticSpan;
use std::path::Path;

use super::Problems;
use crate::app::lsp_diagnostics::spans_for;

impl Problems {
    pub(in crate::app) fn lsp_diagnostic_spans(
        &self,
        path: &Path,
        lines: &[String],
        rows: &[usize],
    ) -> Vec<DiagnosticSpan> {
        let diagnostics: Vec<Diagnostic> = self
            .lsp_problems_for_path(path)
            .into_iter()
            .map(super::Problem::to_diagnostic)
            .collect();
        spans_for(&diagnostics, lines, rows)
    }

    pub(in crate::app) fn active_lsp_diagnostic_spans(
        &self,
        path: &Path,
        lines: &[String],
        rows: &[usize],
    ) -> Vec<DiagnosticSpan> {
        if self.invalidated_lsp.contains(path) {
            return Vec::new();
        }
        self.lsp_diagnostic_spans(path, lines, rows)
    }

    pub(in crate::app) fn lsp_diagnostics_in_range(
        &self,
        path: &Path,
        start: CursorPosition,
        end: CursorPosition,
    ) -> Vec<Diagnostic> {
        if self.invalidated_lsp.contains(path) {
            return Vec::new();
        }
        let start = diagnostic_position(start);
        let end = diagnostic_position(end);
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let mut diagnostics: Vec<Diagnostic> = self
            .lsp_problems_for_path(path)
            .into_iter()
            .map(super::Problem::to_diagnostic)
            .filter(|diagnostic| diagnostic.range.end >= start && diagnostic.range.start <= end)
            .collect();
        diagnostics.sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        diagnostics
    }
}

fn diagnostic_position(value: CursorPosition) -> DiagnosticPosition {
    DiagnosticPosition {
        line: value.line,
        character: value.column,
    }
}
