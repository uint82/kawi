mod chrome;
mod preview;
mod rows;

use anyhow::{Context, Result};

use super::furniture::write_spaces;
use crossterm::{cursor::MoveTo, execute};
use std::io::{Stdout, Write};

use self::chrome::{draw_box, draw_divider, draw_rule};
use self::preview::draw_preview;
use self::rows::{draw_footer, draw_results};
use super::draw_surface;
use super::overlay::clear_overlay_rect;
use crate::display;
use crate::frame::{Frame, PickerMenu, Rect};
use crate::paint;
use crate::picker_layout;
use crate::surface::{saturate_u16, Surface};
use crate::text::display_width;

const PROMPT_PREFIX: &str = "> ";
const PROMPT_PREFIX_WIDTH: usize = 2;
const QUERY_TABSTOP: usize = 4;

pub(super) fn draw(surface: &mut Surface, frame: &Frame, picker: &PickerMenu<'_>) -> Result<()> {
    draw_surface(surface, frame)?;
    let layout = picker_layout::layout(picker_layout::area(frame.viewport), picker.preview_enabled);
    if layout.prompt.width <= PROMPT_PREFIX_WIDTH || layout.prompt.height == 0 {
        return Ok(());
    }
    clear_overlay_rect(surface, layout.frame, frame.theme)?;
    draw_box(surface, frame, layout.frame, picker.title)?;
    draw_prompt(surface, frame, picker, layout.prompt)?;
    draw_rule(surface, frame, layout.rule)?;
    draw_results(surface, frame, picker, layout.results)?;
    draw_divider(surface, frame, layout.divider)?;
    draw_preview(surface, frame, picker.preview.as_ref(), layout.preview)?;
    draw_footer(surface, frame, picker, layout.footer)?;
    Ok(())
}

pub(super) fn place_cursor(out: &mut Stdout, frame: &Frame, picker: &PickerMenu<'_>) -> Result<()> {
    let layout = picker_layout::layout(picker_layout::area(frame.viewport), picker.preview_enabled);
    place_prompt_cursor(out, picker, layout.prompt)
}

fn draw_prompt(
    out: &mut Surface,
    frame: &Frame,
    picker: &PickerMenu<'_>,
    rect: Rect,
) -> Result<()> {
    out.move_to(rect.x, rect.y);
    out.set_foreground(frame.theme.non_text);
    write!(out, "{PROMPT_PREFIX}").context("write picker prompt marker")?;
    paint::apply_colors(
        out,
        frame.theme.base.foreground,
        frame.theme.float_background,
    );
    let view = prompt_view(picker.query, picker.cursor, rect.width);
    write!(out, "{}", view.text).context("write picker prompt")?;
    write_padding(
        out,
        view.text_width,
        rect.width.saturating_sub(PROMPT_PREFIX_WIDTH),
    )
}

struct PromptView {
    text: String,
    text_width: usize,
    cursor: usize,
}

fn prompt_view(query: &str, cursor: usize, width: usize) -> PromptView {
    let available = width.saturating_sub(PROMPT_PREFIX_WIDTH);
    let prefix: String = query.chars().take(cursor).collect();
    let cursor_column = display_width(&prefix);
    let offset = cursor_column
        .saturating_add(1)
        .saturating_sub(available)
        .min(cursor_column);
    let text = display::slice_screen(
        query,
        offset,
        offset.saturating_add(available),
        QUERY_TABSTOP,
    );
    PromptView {
        text_width: display_width(&text),
        cursor: cursor_column.saturating_sub(offset),
        text,
    }
}

fn place_prompt_cursor(out: &mut Stdout, picker: &PickerMenu<'_>, rect: Rect) -> Result<()> {
    let view = prompt_view(picker.query, picker.cursor, rect.width);
    let column = rect
        .x
        .saturating_add(PROMPT_PREFIX_WIDTH)
        .saturating_add(view.cursor)
        .min(rect.right().saturating_sub(1));
    execute!(out, MoveTo(saturate_u16(column), saturate_u16(rect.y)))
        .context("place picker cursor")?;
    Ok(())
}

pub(super) fn write_padding(out: &mut Surface, used: usize, width: usize) -> Result<()> {
    write_spaces(out, width.saturating_sub(used))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::frame::{CursorStyle, PickerLine, PickerPreview};
    use crate::statusbar::StatusBarConfig;
    use crate::theme::Theme;
    use kawi_editor::Viewport;

    struct DrawnPicker {
        out: Surface,
        theme: Theme,
        layout: picker_layout::PickerLayout,
    }

    fn draw_with_selected_bottom_row(width: usize, height: usize) -> DrawnPicker {
        let theme = Theme::default();
        let viewport = Viewport::new(height, width);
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
        let layout = picker_layout::layout(picker_layout::area(&viewport), true);
        let items: Vec<PickerLine<'_>> = (0..layout.results.height)
            .map(|_| PickerLine {
                icon: None,
                primary: "row",
                detail: None,
                deprecated: false,
            })
            .collect();
        let lines = vec!["line".to_string()];
        let preview = PickerPreview {
            icon: None,
            title: "file.rs",
            lines: &lines,
            first_line: 0,
            total_lines: 1,
            top_line: 0,
            left: 0,
            focus_line: None,
            syntax_spans: &[],
            tabstop: 8,
        };
        let picker = PickerMenu {
            title: "Test",
            query: "",
            cursor: 0,
            items: &items,
            selected: Some(items.len() - 1),
            top: Some(0),
            left: None,
            loading: false,
            status: None,
            replace_hint: false,
            file_hint: false,
            preview_enabled: true,
            preview: Some(preview),
        };
        let mut out = Surface::new(
            width,
            height + 1,
            theme.base.foreground,
            theme.base.background,
        );
        draw(&mut out, &frame, &picker).expect("draw picker");
        DrawnPicker { out, theme, layout }
    }

    #[test]
    fn vertical_divider_uses_the_float_background_after_a_selected_bottom_row() {
        let drawn = draw_with_selected_bottom_row(80, 22);
        let divider = drawn.layout.divider.expect("divider");
        assert_eq!(divider.width, 1);
        assert_eq!(
            drawn
                .out
                .cell(divider.x, divider.y)
                .expect("divider cell")
                .style()
                .background(),
            drawn.theme.float_background
        );
    }

    #[test]
    fn horizontal_divider_uses_the_float_background_after_a_selected_bottom_row() {
        let drawn = draw_with_selected_bottom_row(40, 22);
        let divider = drawn.layout.divider.expect("divider");
        assert!(divider.width > 1);
        assert_eq!(
            drawn
                .out
                .cell(divider.x, divider.y)
                .expect("divider cell")
                .style()
                .background(),
            drawn.theme.float_background
        );
    }

    #[test]
    fn preview_title_uses_the_float_background_after_a_selected_bottom_row() {
        let drawn = draw_with_selected_bottom_row(80, 22);
        let preview = drawn.layout.preview.expect("preview");
        let title = drawn.out.cell(preview.x, preview.y).expect("preview title");
        let padding = drawn
            .out
            .cell(preview.right() - 1, preview.y)
            .expect("preview title padding");
        assert_eq!(title.style().background(), drawn.theme.float_background);
        assert_eq!(padding.style().background(), drawn.theme.float_background);
    }

    #[test]
    fn prompt_scrolls_to_keep_the_cursor_visible() {
        let view = prompt_view("abcdefghij", 10, 8);
        assert_eq!(view.text, "fghij");
        assert_eq!(view.cursor, 5);
    }

    #[test]
    fn prompt_keeps_the_cursor_in_view_for_wide_characters() {
        let view = prompt_view("ab\u{4e2d}cd", 3, 8);
        assert_eq!(view.text, "ab\u{4e2d}cd");
        assert_eq!(view.cursor, 4);
    }
}
