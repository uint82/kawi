use super::*;

use crate::frame::CursorStyle;
use crate::statusbar::StatusBarConfig;
use crate::theme::Theme;
use kawi_syntax::{registry, SyntaxSpan};

fn preview(lines: &[String], first_line: usize, focus_line: Option<usize>) -> PickerPreview<'_> {
    preview_with_total(lines, first_line, 100, first_line, focus_line)
}

fn preview_at(
    lines: &[String],
    first_line: usize,
    top_line: usize,
    focus_line: Option<usize>,
) -> PickerPreview<'_> {
    preview_with_total(lines, first_line, 100, top_line, focus_line)
}

fn preview_with_total(
    lines: &[String],
    first_line: usize,
    total_lines: usize,
    top_line: usize,
    focus_line: Option<usize>,
) -> PickerPreview<'_> {
    PickerPreview {
        icon: None,
        title: "file.rs",
        lines,
        first_line,
        total_lines,
        top_line,
        left: 0,
        focus_line,
        syntax_spans: &[],
        tabstop: 8,
    }
}

fn row_text(out: &Surface, row: usize, width: usize) -> String {
    (0..width)
        .map(|x| out.cell(x, row).expect("cell").text())
        .collect()
}

#[test]
fn line_numbers_include_the_scroll_offset() {
    let lines = vec!["line".to_string()];
    let preview = preview(&lines, 10, None);
    assert_eq!(preview_line_number(&preview, 5, 2), 18);
}

fn draw(out: &mut Surface, theme: &Theme, preview: &PickerPreview<'_>, rect: Rect) {
    let viewport = Viewport::new(2, 20);
    let statusline = StatusBarConfig::default();
    let frame = Frame {
        panes: &[],
        separators: &[],
        pager: None,
        completion: None,
        overlay: None,
        picker: None,
        replace: None,
        explorer: None,
        debug: None,
        task: None,
        plugin_panels: &[],
        terminal: None,
        viewport: &viewport,
        message: None,
        message_severity: Default::default(),
        prompt: None,
        command: None,
        search: None,
        search_delimiter: '/',
        search_status: None,
        showcmd: None,
        cursor_style: CursorStyle::Block,
        theme,
        statusline: &statusline,
    };
    draw_preview(out, &frame, Some(preview), Some(rect)).expect("draw preview");
}

#[test]
fn colors_nonprintable_placeholders() {
    let theme = Theme::default();
    let lines = vec!["a\u{feff}b".to_string()];
    let preview = preview(&lines, 0, None);
    let rect = Rect::new(0, 0, 16, 2);
    let mut out = Surface::new(16, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    let start = line_number_gutter_width(preview.total_lines).saturating_add(1);
    for x in start..start + 6 {
        let style = out.cell(x, 1).expect("placeholder cell").style();
        assert_eq!(style.foreground(), theme.special_key);
    }
}

#[test]
fn syntax_spans_reach_the_last_text_column() {
    let theme = Theme::default();
    let lines = vec!["012345678901234567890123456789".to_string()];
    let highlight = registry().index_of("keyword").expect("keyword capture");
    let spans = [SyntaxSpan {
        row: 0,
        start: 0,
        end: 30,
        highlight,
    }];
    let mut preview = preview(&lines, 0, None);
    preview.syntax_spans = &spans;
    let rect = Rect::new(0, 0, 16, 2);
    let mut out = Surface::new(16, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    let expected = theme
        .syntax
        .style(highlight)
        .and_then(|style| style.foreground)
        .expect("keyword color");
    assert_eq!(
        out.cell(15, 1)
            .expect("last text cell")
            .style()
            .foreground(),
        expected
    );
}

#[test]
fn title_icon_precedes_the_title() {
    let theme = Theme::default();
    let mut preview = preview(&[], 0, None);
    let icon = crate::icons::for_file("file.rs");
    preview.icon = Some(icon);
    let rect = Rect::new(0, 0, 16, 1);
    let mut out = Surface::new(16, 1, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(out.cell(0, 0).expect("icon").text(), icon.glyph);
    assert_eq!(out.cell(2, 0).expect("title").text(), "f");
}

#[test]
fn explicit_top_draws_that_document_line_first() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..110).map(|line| format!("line-{line}")).collect();
    let preview = preview_at(&lines, 10, 25, None);
    let rect = Rect::new(0, 0, 20, 2);
    let mut out = Surface::new(20, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(row_text(&out, 1, 20).trim_end(), " 26 line-25");
}

#[test]
fn syntax_spans_align_with_the_explicit_top() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..110).map(|line| format!("row-{line}")).collect();
    let highlight = registry().index_of("keyword").expect("keyword capture");
    let spans = [SyntaxSpan {
        row: 25,
        start: 0,
        end: 3,
        highlight,
    }];
    let mut preview = preview_at(&lines, 10, 25, None);
    preview.syntax_spans = &spans;
    let rect = Rect::new(0, 0, 20, 4);
    let mut out = Surface::new(20, 4, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    let expected = theme
        .syntax
        .style(highlight)
        .and_then(|style| style.foreground)
        .expect("keyword color");
    assert_eq!(
        out.cell(4, 1).expect("syntax cell").style().foreground(),
        expected
    );
}

#[test]
fn focus_highlight_follows_the_explicit_top() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..110).map(|line| format!("row-{line}")).collect();
    let preview = preview_at(&lines, 10, 25, Some(26));
    let rect = Rect::new(0, 0, 20, 4);
    let mut out = Surface::new(20, 4, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(
        out.cell(4, 2).expect("focus cell").style().background(),
        theme.selection.background
    );
}

#[test]
fn focus_highlight_is_absent_when_the_focus_line_is_scrolled_out() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..110).map(|line| format!("row-{line}")).collect();
    let preview = preview_at(&lines, 10, 25, Some(30));
    let rect = Rect::new(0, 0, 20, 4);
    let mut out = Surface::new(20, 4, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(
        out.cell(4, 1).expect("body cell").style().background(),
        theme.float_background
    );
}

#[test]
fn gutter_width_stays_stable_when_the_loaded_slice_changes() {
    let lines = vec!["line".to_string()];
    let start = preview_with_total(&lines, 0, 1000, 0, None);
    let later = preview_with_total(&lines, 500, 1000, 500, None);
    assert_eq!(
        line_number_gutter_width(start.total_lines),
        line_number_gutter_width(later.total_lines)
    );
}

#[test]
fn stale_top_clamps_to_the_last_visible_slice_rows() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..30).map(|line| format!("line-{line}")).collect();
    let preview = preview_with_total(&lines, 10, 100, 90, None);
    let rect = Rect::new(0, 0, 20, 3);
    let mut out = Surface::new(20, 3, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(row_text(&out, 1, 20).trim_end(), " 29 line-28");
}

#[test]
fn stale_top_before_the_slice_starts_at_the_loaded_lines() {
    let theme = Theme::default();
    let lines: Vec<String> = (10..30).map(|line| format!("line-{line}")).collect();
    let preview = preview_with_total(&lines, 10, 100, 0, None);
    let rect = Rect::new(0, 0, 20, 3);
    let mut out = Surface::new(20, 3, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(row_text(&out, 1, 20).trim_end(), " 11 line-10");
}

#[test]
fn title_icon_resets_a_stale_selection_background() {
    let theme = Theme::default();
    let mut preview = preview(&[], 0, None);
    preview.icon = Some(crate::icons::for_file("file.rs"));
    let rect = Rect::new(0, 0, 16, 1);
    let mut out = Surface::new(16, 1, theme.base.foreground, theme.base.background);
    out.set_colors(theme.selection.foreground, theme.selection.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(
        out.cell(0, 0).expect("icon").style().background(),
        theme.float_background
    );
}

#[test]
fn explicit_left_slices_source_lines_and_keeps_line_numbers_fixed() {
    let theme = Theme::default();
    let lines = vec!["0123456789".to_string()];
    let mut preview = preview(&lines, 10, None);
    preview.left = 3;
    let rect = Rect::new(0, 0, 16, 2);
    let mut out = Surface::new(16, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(row_text(&out, 1, 16).trim_end(), " 11 3456789");
}

#[test]
fn left_offset_pads_a_wide_character_cut_at_the_edge() {
    let theme = Theme::default();
    let lines = vec!["中ab".to_string()];
    let mut preview = preview(&lines, 10, None);
    preview.left = 1;
    let rect = Rect::new(0, 0, 16, 2);
    let mut out = Surface::new(16, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(out.cell(4, 1).expect("padding").text(), " ");
    assert_eq!(out.cell(5, 1).expect("text").text(), "a");
    assert_eq!(out.cell(6, 1).expect("text").text(), "b");
}

#[test]
fn syntax_spans_follow_the_explicit_left_column() {
    let theme = Theme::default();
    let lines = vec!["0123456789".to_string()];
    let highlight = registry().index_of("keyword").expect("keyword capture");
    let spans = [SyntaxSpan {
        row: 0,
        start: 0,
        end: 5,
        highlight,
    }];
    let mut preview = preview(&lines, 0, None);
    preview.left = 3;
    preview.syntax_spans = &spans;
    let rect = Rect::new(0, 0, 16, 2);
    let mut out = Surface::new(16, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    let expected = theme
        .syntax
        .style(highlight)
        .and_then(|style| style.foreground)
        .expect("keyword color");
    assert_eq!(
        out.cell(4, 1)
            .expect("first visible span cell")
            .style()
            .foreground(),
        expected
    );
    assert_eq!(
        out.cell(5, 1)
            .expect("last visible span cell")
            .style()
            .foreground(),
        expected
    );
    assert_ne!(
        out.cell(6, 1).expect("after span").style().foreground(),
        expected
    );
}

#[test]
fn special_key_placeholders_follow_the_explicit_left_column() {
    let theme = Theme::default();
    let lines = vec!["abc\u{feff}def".to_string()];
    let mut preview = preview(&lines, 0, None);
    preview.left = 2;
    let rect = Rect::new(0, 0, 20, 2);
    let mut out = Surface::new(20, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(
        out.cell(4, 1).expect("plain cell").style().foreground(),
        theme.base.foreground
    );
    assert_eq!(
        out.cell(5, 1).expect("placeholder").style().foreground(),
        theme.special_key
    );
    assert_eq!(
        out.cell(9, 1).expect("placeholder").style().foreground(),
        theme.special_key
    );
    assert_eq!(
        out.cell(10, 1).expect("placeholder").style().foreground(),
        theme.special_key
    );
    assert_eq!(
        out.cell(11, 1).expect("plain cell").style().foreground(),
        theme.base.foreground
    );
}

#[test]
fn focus_highlight_patches_only_the_visible_slice() {
    let theme = Theme::default();
    let lines = vec!["0123456789".to_string()];
    let mut preview = preview_with_total(&lines, 0, 1, 0, Some(0));
    preview.left = 3;
    let rect = Rect::new(0, 0, 10, 2);
    let mut out = Surface::new(10, 2, theme.base.foreground, theme.base.background);
    draw(&mut out, &theme, &preview, rect);
    assert_eq!(
        out.cell(2, 1)
            .expect("visible focus start")
            .style()
            .background(),
        theme.selection.background
    );
    assert_eq!(
        out.cell(8, 1)
            .expect("visible focus end")
            .style()
            .background(),
        theme.selection.background
    );
    assert_eq!(
        out.cell(9, 1).expect("padding").style().background(),
        theme.float_background
    );
}
