use super::*;
use crate::frame::{VirtualText, VirtualTextKind, VirtualTextPlacement};
use crate::icons;
use crate::paint;
use crate::render::highlight::patch::{patch_span_at, PatchTarget};
use crate::render::virtual_text::{
    apply_virtual_text_style, draw_left_virtual_text, finish_virtual_text, virtual_text_segments,
};

#[test]
fn virtual_text_sits_after_the_line_and_clips() {
    let text = VirtualText::diagnostic("message", crate::frame::DiagnosticSeverity::Error);
    let segments = virtual_text_segments(10, 30, [&text]);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].column, 11);
    assert_eq!(segments[0].clipped, "message");
    let long = VirtualText::diagnostic("abcdefghijklmnop", crate::frame::DiagnosticSeverity::Error);
    let segments = virtual_text_segments(0, 14, [&long]);
    assert_eq!(segments[0].column, 1);
    assert_eq!(segments[0].clipped, "abcdefghijklm");
    assert!(virtual_text_segments(25, 30, [&text]).is_empty());
}

#[test]
fn virtual_text_uses_display_width_for_tabs_and_wide_characters() {
    let text = VirtualText::diagnostic("中abc", crate::frame::DiagnosticSeverity::Warning);
    let line_width = crate::display::screen_len("a\tb", 8);
    assert_eq!(line_width, 9);
    let segments = virtual_text_segments(line_width, 19, [&text]);
    assert_eq!(segments[0].column, 10);
    assert_eq!(segments[0].clipped, "中abc");
    let wide = VirtualText::diagnostic("中中中中中", crate::frame::DiagnosticSeverity::Warning);
    let segments = virtual_text_segments(line_width, 19, [&wide]);
    assert_eq!(segments[0].column, 10);
    assert_eq!(segments[0].clipped, "中中中中");
}

#[test]
fn plugin_virtual_text_follows_diagnostics() {
    let diagnostic = VirtualText::diagnostic("message", crate::frame::DiagnosticSeverity::Error);
    let plugin = VirtualText::plugin("note", plugin_style(false));
    let segments = virtual_text_segments(0, 40, [&diagnostic, &plugin]);
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[1].column, 9);
    assert_eq!(segments[1].clipped, "note");
}

#[test]
fn metadata_virtual_text_is_placed_before_the_line() {
    let text = VirtualText::metadata("-rw-r--r--    13 2026-10-28 14:32");
    assert_eq!(text.placement, VirtualTextPlacement::BeforeLine);
    assert!(virtual_text_segments(4, 50, [&text]).is_empty());
}

#[test]
fn metadata_suffix_virtual_text_is_placed_after_the_line() {
    let text = VirtualText::metadata_suffix(" -> target.txt");
    assert_eq!(text.placement, VirtualTextPlacement::AfterLine);
    let segments = virtual_text_segments(4, 50, [&text]);
    assert_eq!(segments[0].column, 5);
    assert_eq!(segments[0].clipped, " -> target.txt");
}

#[test]
fn virtual_text_restores_base_colors() {
    let theme = Theme::default();
    let mut out = surface(1, 1, &theme);
    paint::apply_faded_text(&mut out, theme.diagnostic_error);
    finish_virtual_text(&mut out, &theme).unwrap();
    out.write_text("x");
    let style = out.cell(0, 0).expect("restored cell").style();
    assert_eq!(style.foreground(), theme.base.foreground);
    assert_eq!(style.background(), theme.base.background);
    assert!(!style.is_dim());
}

#[test]
fn diagnostic_virtual_text_uses_the_raw_color() {
    let theme = Theme::default();
    let mut out = surface(1, 1, &theme);
    apply_virtual_text_style(
        &mut out,
        &theme,
        VirtualTextKind::Diagnostic(DiagnosticSeverity::Error),
    );
    out.write_text("x");
    let style = out.cell(0, 0).expect("diagnostic cell").style();
    assert_eq!(style.foreground(), theme.diagnostic_error);
    assert!(!style.is_dim());
}

#[test]
fn directory_icon_and_metadata_share_the_prefix() {
    let theme = Theme::default();
    let mut out = surface(10, 1, &theme);
    let lines = lines_of("alpha.txt");
    let rows = [0];
    let status = status();
    let texts = vec![vec![
        VirtualText::icon(icons::for_file("alpha.txt")),
        VirtualText::metadata("rw"),
    ]];
    let mut pane = pane_frame(
        PaneParts {
            lines: &lines,
            rows: &rows,
            ..PaneParts::default()
        },
        &status,
    );
    pane.left_width = 4;
    pane.virtual_texts = &texts;
    draw_left_virtual_text(&mut out, &pane, &theme, 0).unwrap();
    assert_eq!(
        out.cell(0, 0).expect("icon").text(),
        icons::for_file("alpha.txt").glyph
    );
    assert_eq!(out.cell(2, 0).expect("metadata").text(), "r");
    assert_eq!(out.cell(3, 0).expect("metadata").text(), "w");
}

#[test]
fn icon_virtual_text_uses_the_icon_color() {
    let theme = Theme::default();
    let mut out = surface(1, 1, &theme);
    let icon = icons::BRANCH;
    apply_virtual_text_style(&mut out, &theme, VirtualTextKind::Icon(icon));
    out.write_text(icon.glyph);
    let style = out.cell(0, 0).expect("icon cell").style();
    assert_eq!(style.foreground(), icon.color.expect("brand color"));
    assert!(!style.is_dim());
}

#[test]
fn plugin_virtual_text_stays_faded() {
    let plugin = plugin_style(false);
    let theme = Theme::default();
    let mut out = surface(1, 1, &theme);
    apply_virtual_text_style(&mut out, &theme, VirtualTextKind::Plugin(plugin));
    out.write_text("x");
    let style = out.cell(0, 0).expect("plugin cell").style();
    assert_eq!(style.foreground(), plugin.accent);
    assert!(style.is_dim());
}

#[test]
fn hidden_plugin_spans_apply_conceal() {
    let style = plugin_style(true);
    let theme = Theme::default();
    let mut out = surface(1, 1, &theme);
    out.write_text(":");
    let span = HighlightSpan {
        screen_row: 0,
        from: 0,
        text: ":".to_string(),
        tint: Tint::Plugin(style),
    };
    patch_span_at(
        &mut out,
        &span,
        PatchTarget {
            x: 0,
            y: 0,
            theme: &theme,
        },
    );
    let cell = out.cell(0, 0).expect("plugin cell");
    assert_eq!(cell.text(), ":");
    assert!(cell.style().is_hidden());
}
