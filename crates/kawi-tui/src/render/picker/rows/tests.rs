use super::*;
use crate::frame::CursorStyle;
use crate::statusbar::StatusBarConfig;
use kawi_editor::Viewport;

fn item(icon: Option<Icon>) -> PickerLine<'static> {
    PickerLine {
        icon,
        primary: "main.rs",
        detail: None,
        deprecated: false,
    }
}

fn file_item(primary: &'static str, detail: Option<&'static str>) -> PickerLine<'static> {
    PickerLine {
        icon: Some(icons::for_file("main.rs")),
        primary,
        detail,
        deprecated: false,
    }
}

fn surface(theme: &Theme) -> Surface {
    Surface::new(16, 1, theme.base.foreground, theme.base.background)
}

#[test]
fn icon_sits_before_the_primary_text() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, false, 0).unwrap();
    assert_eq!(out.cell(0, 0).expect("icon").text(), icon.glyph);
    assert_eq!(out.cell(1, 0).expect("gap").text(), " ");
    assert_eq!(out.cell(2, 0).expect("primary").text(), "m");
}

#[test]
fn icon_uses_its_brand_color() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, false, 0).unwrap();
    assert_eq!(
        out.cell(0, 0).expect("icon").style().foreground(),
        icon.color.expect("brand color")
    );
}

#[test]
fn selected_icon_uses_the_selection_color() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, true, 0).unwrap();
    assert_eq!(
        out.cell(0, 0).expect("icon").style().foreground(),
        theme.selection.foreground
    );
}

#[test]
fn missing_icon_starts_with_the_primary_text() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    draw_result(&mut out, &theme, &item(None), 16, false, 0).unwrap();
    assert_eq!(out.cell(0, 0).expect("primary").text(), "m");
}

fn rows() -> [PickerLine<'static>; 5] {
    ["alpha", "bravo", "charlie", "delta", "echo"].map(|primary| PickerLine {
        icon: None,
        primary,
        detail: None,
        deprecated: false,
    })
}

fn draw_rows(
    items: &[PickerLine<'_>],
    selected: Option<usize>,
    top: Option<usize>,
    left: Option<usize>,
) -> Surface {
    let theme = Theme::default();
    let viewport = Viewport::new(2, 8);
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
        theme: &theme,
        statusline: &statusline,
    };
    let picker = PickerMenu {
        title: "Test",
        query: "",
        cursor: 0,
        items,
        selected,
        top,
        left,
        loading: false,
        status: None,
        replace_hint: false,
        file_hint: false,
        preview_enabled: false,
        preview: None,
    };
    let mut out = Surface::new(8, 2, theme.base.foreground, theme.base.background);
    draw_results(&mut out, &frame, &picker, Rect::new(0, 0, 8, 2)).expect("draw results");
    out
}

#[test]
fn explicit_top_wins_over_selection_scroll() {
    let items = rows();
    let out = draw_rows(&items, Some(3), Some(1), None);
    assert_eq!(out.cell(0, 0).expect("first").text(), "b");
    assert_eq!(out.cell(0, 1).expect("second").text(), "c");
}

#[test]
fn missing_top_scrolls_to_the_selected_row() {
    let items = rows();
    let out = draw_rows(&items, Some(3), None, None);
    assert_eq!(out.cell(0, 0).expect("first").text(), "c");
    assert_eq!(out.cell(0, 1).expect("second").text(), "d");
}

#[test]
fn left_offset_scrolls_the_icon_gap_to_the_left_edge() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = file_item("abcdef", None);
    draw_result(&mut out, &theme, &item, 10, false, 1).unwrap();
    assert_eq!(out.cell(0, 0).expect("icon gap").text(), " ");
    assert_eq!(out.cell(1, 0).expect("primary").text(), "a");
}

#[test]
fn left_offset_removes_the_icon_once_its_cells_scroll_off() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = file_item("abcdef", None);
    draw_result(&mut out, &theme, &item, 10, false, 2).unwrap();
    assert_eq!(out.cell(0, 0).expect("primary").text(), "a");
    assert_eq!(out.cell(5, 0).expect("primary").text(), "f");
    assert_eq!(out.cell(6, 0).expect("padding").text(), " ");
}

#[test]
fn left_offset_shifts_primary_after_the_icon_scrolls_off() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = file_item("abcdef", None);
    draw_result(&mut out, &theme, &item, 10, false, 4).unwrap();
    assert_eq!(out.cell(0, 0).expect("primary").text(), "c");
    assert_eq!(out.cell(3, 0).expect("primary").text(), "f");
    assert_eq!(out.cell(4, 0).expect("padding").text(), " ");
}

#[test]
fn left_offset_spans_the_icon_primary_and_detail() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = file_item("abc", Some("  detail"));
    draw_result(&mut out, &theme, &item, 6, false, 7).unwrap();
    assert_eq!(out.cell(0, 0).expect("detail").text(), "d");
    assert_eq!(out.cell(5, 0).expect("detail").text(), "l");
}

#[test]
fn row_too_narrow_for_an_icon_starts_with_primary_text() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = file_item("abcdef", None);
    draw_result(&mut out, &theme, &item, 1, false, 0).unwrap();
    assert_eq!(out.cell(0, 0).expect("primary").text(), "a");
}

#[test]
fn left_offset_continues_into_the_detail_after_the_primary() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = PickerLine {
        icon: None,
        primary: "abc",
        detail: Some("  detail"),
        deprecated: false,
    };
    draw_result(&mut out, &theme, &item, 8, false, 5).unwrap();
    assert_eq!(out.cell(0, 0).expect("detail").text(), "d");
    assert_eq!(out.cell(5, 0).expect("detail").text(), "l");
    assert_eq!(
        out.cell(0, 0).expect("detail").style().foreground(),
        theme.line_number
    );
}

#[test]
fn left_offset_does_not_split_a_wide_character() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let item = PickerLine {
        icon: None,
        primary: "中ab",
        detail: None,
        deprecated: false,
    };
    draw_result(&mut out, &theme, &item, 8, false, 1).unwrap();
    assert_eq!(out.cell(0, 0).expect("padding").text(), " ");
    assert_eq!(out.cell(1, 0).expect("text").text(), "a");
    assert_eq!(out.cell(2, 0).expect("text").text(), "b");
}

#[test]
fn explicit_left_offset_reaches_result_rows() {
    let items = rows();
    let out = draw_rows(&items, None, Some(0), Some(2));
    assert_eq!(out.cell(0, 0).expect("text").text(), "p");
}
