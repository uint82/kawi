use super::*;

use crate::frame::{DiagnosticSeverity, Sign};
use crate::render::line::draw_visible_lines;

#[test]
fn tints_the_line_number_field_with_the_diagnostic_color() {
    let theme = Theme::default();
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let gutter = vec!["1 ".to_string()];
    let severities = [Some(DiagnosticSeverity::Error)];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter: &gutter,
            diagnostic_line_severities: &severities,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, &theme);
    draw_visible_lines(&mut out, &pane, &theme).expect("draw lines");
    let tint = theme.diagnostic_line_number_background(DiagnosticSeverity::Error);
    assert_eq!(
        out.cell(0, 0).expect("number cell").style().background(),
        tint
    );
    assert_eq!(
        out.cell(1, 0).expect("padding cell").style().background(),
        tint
    );
    assert_eq!(
        out.cell(2, 0).expect("text cell").style().background(),
        theme.base.background
    );
}

#[test]
fn keeps_the_fold_marker_out_of_the_line_number_tint() {
    let theme = Theme::default();
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let gutter = vec!["-1 ".to_string()];
    let severities = [Some(DiagnosticSeverity::Warning)];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter: &gutter,
            diagnostic_line_severities: &severities,
            fold_column_width: 1,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, &theme);
    draw_visible_lines(&mut out, &pane, &theme).expect("draw lines");
    let tint = theme.diagnostic_line_number_background(DiagnosticSeverity::Warning);
    assert_eq!(
        out.cell(0, 0).expect("fold cell").style().background(),
        theme.base.background
    );
    assert_eq!(
        out.cell(1, 0).expect("number cell").style().background(),
        tint
    );
    assert_eq!(
        out.cell(2, 0).expect("padding cell").style().background(),
        tint
    );
}

#[test]
fn keeps_the_sign_column_out_of_the_line_number_tint() {
    let theme = Theme::default();
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let gutter = vec!["1 ".to_string()];
    let signs = [Some(Sign::Diagnostic(DiagnosticSeverity::Error))];
    let severities = [Some(DiagnosticSeverity::Error)];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter: &gutter,
            signs: Some(&signs),
            diagnostic_line_severities: &severities,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, &theme);
    draw_visible_lines(&mut out, &pane, &theme).expect("draw lines");
    let tint = theme.diagnostic_line_number_background(DiagnosticSeverity::Error);
    assert_eq!(
        out.cell(0, 0).expect("sign cell").style().background(),
        theme.base.background
    );
    assert_eq!(
        out.cell(1, 0).expect("number cell").style().background(),
        tint
    );
}

#[test]
fn leaves_the_line_number_background_alone_without_a_diagnostic() {
    let theme = Theme::default();
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let gutter = vec!["1 ".to_string()];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter: &gutter,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, &theme);
    draw_visible_lines(&mut out, &pane, &theme).expect("draw lines");
    assert_eq!(
        out.cell(0, 0).expect("number cell").style().background(),
        theme.base.background
    );
}

#[test]
fn skips_the_tint_when_only_the_fold_column_is_visible() {
    let theme = Theme::default();
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let gutter = vec!["-".to_string()];
    let severities = [Some(DiagnosticSeverity::Error)];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter: &gutter,
            diagnostic_line_severities: &severities,
            fold_column_width: 1,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, &theme);
    draw_visible_lines(&mut out, &pane, &theme).expect("draw lines");
    assert_eq!(
        out.cell(0, 0).expect("fold cell").style().background(),
        theme.base.background
    );
}
