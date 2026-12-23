use anyhow::{Context, Result};
use std::io::Write;

use super::super::highlight::{patch_spans_at, syntax_highlight_spans, PatchTarget, SpanView};
use super::super::special_key::{draw_special_keys, SpecialKeyArea, SpecialKeyDraw};
use super::write_padding;
use crate::display;
use crate::frame::{Frame, PickerPreview, Rect};
use crate::icons::ICON_CELLS;
use crate::paint;
use crate::surface::{StylePatch, Surface};
use crate::text::{
    display_width, line_number_gutter_width, sanitize_text, truncate_to_display_width,
};
use kawi_editor::Viewport;

pub(super) fn draw_preview(
    out: &mut Surface,
    frame: &Frame,
    preview: Option<&PickerPreview<'_>>,
    rect: Option<Rect>,
) -> Result<()> {
    let (Some(preview), Some(rect)) = (preview, rect) else {
        return Ok(());
    };
    if rect.width == 0 || rect.height == 0 {
        return Ok(());
    }
    draw_title(out, frame, preview, rect)?;
    if rect.height < 2 || preview.lines.is_empty() {
        return Ok(());
    }
    let body = Rect::new(
        rect.x,
        rect.y.saturating_add(1),
        rect.width,
        rect.height.saturating_sub(1),
    );
    let first = preview
        .top_line
        .saturating_sub(preview.first_line)
        .min(preview.lines.len().saturating_sub(body.height));
    let view = PreviewView {
        preview,
        lines: &preview.lines[first..],
        first,
        rect: body,
        gutter_width: line_number_gutter_width(preview.total_lines),
        left: preview.left,
    };
    draw_lines(out, frame, &view)?;
    draw_highlights(out, frame, &view)
}

fn draw_title(
    out: &mut Surface,
    frame: &Frame,
    preview: &PickerPreview<'_>,
    rect: Rect,
) -> Result<()> {
    out.move_to(rect.x, rect.y);
    paint::apply_colors(out, frame.theme.line_number, frame.theme.float_background);
    let icon = preview.icon.filter(|_| rect.width >= ICON_CELLS);
    let icon_width = if icon.is_some() { ICON_CELLS } else { 0 };
    if let Some(icon) = icon {
        out.set_foreground(frame.theme.icon_color(icon));
        write!(out, "{} ", icon.glyph).context("write preview icon")?;
    }
    out.set_foreground(frame.theme.line_number);
    let title = sanitize_text(preview.title);
    let title = truncate_to_display_width(&title, rect.width.saturating_sub(icon_width));
    write!(out, "{title}").context("write preview title")?;
    write_padding(
        out,
        icon_width.saturating_add(display_width(title)),
        rect.width,
    )
}

struct PreviewView<'a, 'b> {
    preview: &'b PickerPreview<'a>,
    lines: &'a [String],
    first: usize,
    rect: Rect,
    gutter_width: usize,
    left: usize,
}

fn preview_line_number(preview: &PickerPreview<'_>, first: usize, offset: usize) -> usize {
    preview
        .first_line
        .saturating_add(first)
        .saturating_add(offset)
        .saturating_add(1)
}

fn draw_lines(out: &mut Surface, frame: &Frame, view: &PreviewView<'_, '_>) -> Result<()> {
    let text_width = view.rect.width.saturating_sub(view.gutter_width);
    for (offset, line) in view.lines.iter().take(view.rect.height).enumerate() {
        let row = view.rect.y.saturating_add(offset);
        out.move_to(view.rect.x, row);
        write_line_number(out, frame, view, offset)?;
        paint::apply_colors(
            out,
            frame.theme.base.foreground,
            frame.theme.float_background,
        );
        let text = display::slice_screen(
            line,
            view.left,
            view.left.saturating_add(text_width),
            view.preview.tabstop,
        );
        write!(out, "{text}").context("write preview line")?;
        write_padding(out, display_width(&text), text_width)?;
    }
    Ok(())
}

fn write_line_number(
    out: &mut Surface,
    frame: &Frame,
    view: &PreviewView<'_, '_>,
    offset: usize,
) -> Result<()> {
    let number = preview_line_number(view.preview, view.first, offset);
    out.set_colors(frame.theme.line_number, frame.theme.float_background);
    let width = view.gutter_width.saturating_sub(1);
    write!(out, "{number:>width$} ").context("write preview line number")
}

fn draw_highlights(out: &mut Surface, frame: &Frame, view: &PreviewView<'_, '_>) -> Result<()> {
    let text_width = view.rect.width.saturating_sub(view.gutter_width);
    let top = view.preview.first_line.saturating_add(view.first);
    let mut viewport = Viewport::new(view.rect.height, view.rect.width);
    viewport.place_top(top, view.preview.total_lines.max(1));
    let span_view = SpanView {
        window: view.lines,
        rows: std::borrow::Cow::Owned((top..top.saturating_add(view.lines.len())).collect()),
        viewport: &viewport,
        gutter: view.gutter_width,
        leftcol: view.left,
        tabstop: view.preview.tabstop,
    };
    patch_spans_at(
        out,
        &syntax_highlight_spans(view.preview.syntax_spans, &span_view),
        PatchTarget {
            x: view.rect.x.saturating_add(view.gutter_width),
            y: view.rect.y,
            theme: frame.theme,
        },
    );
    draw_special_keys(
        out,
        SpecialKeyDraw::from_area(
            view.lines,
            SpecialKeyArea {
                x: view.rect.x.saturating_add(view.gutter_width),
                y: view.rect.y,
                width: text_width,
                height: view.rect.height,
                leftcol: view.left,
                tabstop: view.preview.tabstop,
            },
            frame.theme.special_key,
        ),
    );
    if let Some(focus) = view.preview.focus_line {
        let Some(offset) = focus.checked_sub(top) else {
            return Ok(());
        };
        if offset >= view.rect.height {
            return Ok(());
        }
        if let Some(line) = view.lines.get(offset) {
            patch_focus_line(out, frame, view, FocusLine { text: line, offset });
        }
    }
    Ok(())
}

struct FocusLine<'a> {
    text: &'a str,
    offset: usize,
}

fn patch_focus_line(
    out: &mut Surface,
    frame: &Frame,
    view: &PreviewView<'_, '_>,
    focus: FocusLine<'_>,
) {
    let width = view.rect.width.saturating_sub(view.gutter_width);
    let text = display::slice_screen(
        focus.text,
        view.left,
        view.left.saturating_add(width),
        view.preview.tabstop,
    );
    out.patch_range(
        view.rect.x.saturating_add(view.gutter_width),
        view.rect.y.saturating_add(focus.offset),
        display_width(&text),
        StylePatch {
            background: Some(frame.theme.selection.background),
            ..StylePatch::default()
        },
    );
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
