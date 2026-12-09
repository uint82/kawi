use super::*;

use crate::frame::{DiagnosticSeverity, Sign};
use crate::render::furniture::draw_filler_rows;
use crate::render::line::draw_visible_lines;

fn rendered_line(
    theme: &Theme,
    gutter: &[String],
    severities: &[Option<DiagnosticSeverity>],
    signs: Option<&[Option<Sign>]>,
    fold_column_width: usize,
) -> Surface {
    let lines = vec!["fn".to_string()];
    let rows = vec![0];
    let status = status();
    let pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            gutter,
            signs,
            diagnostic_line_severities: severities,
            fold_column_width,
            ..PaneParts::default()
        },
        &status,
    );
    let mut out = surface(16, 2, theme);
    draw_visible_lines(&mut out, &pane, theme).expect("draw lines");
    out
}

#[test]
fn filler_rows_use_the_configured_end_of_buffer_char() {
    let theme = Theme::default();
    let status = status();
    let mut pane = pane_frame(PaneParts::default(), &status);
    pane.eob_fill = '.';
    let mut out = surface(16, 2, &theme);
    draw_filler_rows(&mut out, &pane, &theme).expect("draw filler");
    assert_eq!(out.cell(0, 0).expect("filler cell").text(), ".");
}

#[test]
fn fills_the_line_number_field_with_the_diagnostic_color() {
    let theme = Theme::default();
    let gutter = vec!["1 ".to_string()];
    let severities = [Some(DiagnosticSeverity::Error)];
    let out = rendered_line(&theme, &gutter, &severities, None, 0);
    let fill = theme.diagnostic_color(DiagnosticSeverity::Error);
    assert_eq!(
        out.cell(0, 0).expect("number cell").style().background(),
        fill
    );
    assert_eq!(
        out.cell(1, 0).expect("padding cell").style().background(),
        fill
    );
    assert_eq!(
        out.cell(2, 0).expect("text cell").style().background(),
        theme.base.background
    );
}

#[test]
fn keeps_the_line_number_readable_on_the_diagnostic_fill() {
    let theme = Theme::default();
    let gutter = vec!["1 ".to_string()];
    let severities = [Some(DiagnosticSeverity::Error)];
    let out = rendered_line(&theme, &gutter, &severities, None, 0);
    assert_eq!(
        out.cell(0, 0).expect("number cell").style().foreground(),
        theme.base.background
    );
    assert_eq!(
        out.cell(1, 0).expect("padding cell").style().foreground(),
        theme.base.background
    );
    assert_eq!(
        out.cell(2, 0).expect("text cell").style().foreground(),
        theme.base.foreground
    );
}

#[test]
fn keeps_the_fold_marker_out_of_the_line_number_fill() {
    let theme = Theme::default();
    let gutter = vec!["-1 ".to_string()];
    let severities = [Some(DiagnosticSeverity::Warning)];
    let out = rendered_line(&theme, &gutter, &severities, None, 1);
    let fill = theme.diagnostic_color(DiagnosticSeverity::Warning);
    let fold = out.cell(0, 0).expect("fold cell").style();
    assert_eq!(fold.background(), theme.base.background);
    assert_eq!(fold.foreground(), theme.line_number);
    assert_eq!(
        out.cell(1, 0).expect("number cell").style().background(),
        fill
    );
    assert_eq!(
        out.cell(2, 0).expect("padding cell").style().background(),
        fill
    );
}

#[test]
fn keeps_the_sign_column_out_of_the_line_number_fill() {
    let theme = Theme::default();
    let gutter = vec!["1 ".to_string()];
    let signs = [Some(Sign::Diagnostic(DiagnosticSeverity::Error))];
    let severities = [Some(DiagnosticSeverity::Error)];
    let out = rendered_line(&theme, &gutter, &severities, Some(&signs), 0);
    let fill = theme.diagnostic_color(DiagnosticSeverity::Error);
    let sign = out.cell(0, 0).expect("sign cell").style();
    assert_eq!(sign.foreground(), theme.diagnostic_error);
    assert_eq!(sign.background(), theme.base.background);
    let number = out.cell(1, 0).expect("number cell").style();
    assert_eq!(number.background(), fill);
    assert_eq!(number.foreground(), theme.base.background);
}

#[test]
fn leaves_the_line_number_alone_without_a_diagnostic() {
    let theme = Theme::default();
    let gutter = vec!["1 ".to_string()];
    let out = rendered_line(&theme, &gutter, &[], None, 0);
    let number = out.cell(0, 0).expect("number cell").style();
    assert_eq!(number.background(), theme.base.background);
    assert_eq!(number.foreground(), theme.line_number);
}

#[test]
fn skips_the_fill_when_only_the_fold_column_is_visible() {
    let theme = Theme::default();
    let gutter = vec!["-".to_string()];
    let severities = [Some(DiagnosticSeverity::Error)];
    let out = rendered_line(&theme, &gutter, &severities, None, 1);
    let fold = out.cell(0, 0).expect("fold cell").style();
    assert_eq!(fold.background(), theme.base.background);
    assert_eq!(fold.foreground(), theme.line_number);
}
