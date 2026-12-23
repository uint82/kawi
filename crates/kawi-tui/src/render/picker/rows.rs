use anyhow::{Context, Result};
use crossterm::style::Color;
use std::io::Write;

use super::super::picker_start;
use super::write_padding;
use crate::display;
use crate::frame::{Frame, PickerLine, PickerMenu, Rect};
use crate::icons::{self, Icon};
use crate::paint;
use crate::surface::Surface;
use crate::text::{count_label, display_width, sanitize_text, truncate_to_display_width};
use crate::theme::Theme;

pub(super) fn draw_results(
    out: &mut Surface,
    frame: &Frame,
    picker: &PickerMenu<'_>,
    rect: Rect,
) -> Result<()> {
    if rect.height == 0 {
        return Ok(());
    }
    let start = picker
        .top
        .unwrap_or_else(|| picker_start(rect.height, picker.selected));
    let left = picker.left.unwrap_or(0);
    for offset in 0..rect.height {
        let row = rect.y.saturating_add(offset);
        out.move_to(rect.x, row);
        let index = start.saturating_add(offset);
        let Some(item) = picker.items.get(index) else {
            fill_row(out, frame, rect.width)?;
            continue;
        };
        draw_result(
            out,
            frame.theme,
            item,
            rect.width,
            picker.selected == Some(index),
            left,
        )?;
    }
    Ok(())
}

fn draw_result(
    out: &mut Surface,
    theme: &Theme,
    item: &PickerLine<'_>,
    width: usize,
    selected: bool,
    left: usize,
) -> Result<()> {
    apply_result_colors(out, theme, selected);
    let icon = item.icon.filter(|_| width >= icons::ICON_CELLS);
    let icon_cells = icon.map_or(0, |_| icons::ICON_CELLS);
    let icon_used = match icon {
        Some(icon) => write_icon(out, icon, result_icon_color(theme, icon, selected), left)?,
        None => 0,
    };
    apply_result_colors(out, theme, selected);
    out.set_crossed_out(item.deprecated);
    let primary = sanitize_text(item.primary);
    let used = write_row_text(
        out,
        theme,
        item,
        &primary,
        width.saturating_sub(icon_used),
        left.saturating_sub(icon_cells),
    )?;
    out.set_crossed_out(false);
    write_padding(out, icon_used.saturating_add(used), width)
}

fn result_icon_color(theme: &Theme, icon: Icon, selected: bool) -> Color {
    if selected {
        theme.selection.foreground
    } else {
        theme.icon_color(icon)
    }
}

fn write_icon(out: &mut Surface, icon: Icon, color: Color, left: usize) -> Result<usize> {
    if left >= icons::ICON_CELLS {
        return Ok(0);
    }
    out.set_foreground(color);
    if left == 0 {
        write!(out, "{} ", icon.glyph).context("write picker icon")?;
    } else {
        write!(out, " ").context("write picker icon gap")?;
    }
    Ok(icons::ICON_CELLS - left)
}

fn apply_result_colors(out: &mut Surface, theme: &Theme, selected: bool) {
    if selected {
        paint::apply_match(out, &theme.selection);
        return;
    }
    paint::apply_colors(out, theme.base.foreground, theme.float_background);
}

fn write_row_text(
    out: &mut Surface,
    theme: &Theme,
    item: &PickerLine<'_>,
    primary: &str,
    width: usize,
    left: usize,
) -> Result<usize> {
    let primary_width = display_width(primary);
    let mut used = 0;
    if left < primary_width {
        let visible = row_segment(primary, left, width);
        write!(out, "{visible}").context("write picker result")?;
        used = display_width(&visible);
    }
    out.set_crossed_out(false);
    let Some(detail) = item.detail.filter(|detail| !detail.is_empty()) else {
        return Ok(used);
    };
    let remaining = width.saturating_sub(used);
    if remaining == 0 {
        return Ok(used);
    }
    out.set_foreground(theme.line_number);
    let detail = sanitize_text(detail);
    let offset = left.saturating_sub(primary_width);
    let visible = row_segment(&detail, offset, remaining);
    write!(out, "{visible}").context("write picker result detail")?;
    Ok(used.saturating_add(display_width(&visible)))
}

fn row_segment(text: &str, from: usize, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if from == 0 {
        return truncate_to_display_width(text, width).to_string();
    }
    display::slice_screen(text, from, from.saturating_add(width), 1)
}

pub(super) fn draw_footer(
    out: &mut Surface,
    frame: &Frame,
    picker: &PickerMenu<'_>,
    rect: Rect,
) -> Result<()> {
    if rect.width == 0 || rect.height == 0 {
        return Ok(());
    }
    out.move_to(rect.x, rect.y);
    paint::apply_match(out, &frame.theme.status);
    let footer = picker_footer(picker);
    let footer = truncate_to_display_width(&footer, rect.width);
    write!(out, "{footer}").context("write picker footer")?;
    write_padding(out, display_width(footer), rect.width)?;
    paint::apply_colors(
        out,
        frame.theme.base.foreground,
        frame.theme.float_background,
    );
    Ok(())
}

fn picker_footer(picker: &PickerMenu<'_>) -> String {
    if let Some(status) = picker.status {
        return status.to_string();
    }
    if picker.loading {
        return "Searching...".to_string();
    }
    if picker.query.is_empty() && picker.items.is_empty() {
        return "Type to search  Esc cancel".to_string();
    }
    if picker.items.is_empty() {
        return "No results  Esc cancel".to_string();
    }
    let results = count_label(picker.items.len(), "result", "results");
    if picker.replace_hint {
        return format!("{results}  Enter open  Ctrl-R replace  Tab next  Esc cancel");
    }
    if picker.file_hint {
        return format!(
            "{results}  Enter open  Ctrl-A new  Ctrl-R rename  Ctrl-D delete  Tab next  Esc cancel"
        );
    }
    format!("{results}  Enter open  Tab next  Esc cancel")
}

fn fill_row(out: &mut Surface, frame: &Frame, width: usize) -> Result<()> {
    paint::apply_colors(
        out,
        frame.theme.base.foreground,
        frame.theme.float_background,
    );
    write!(out, "{}", " ".repeat(width)).context("fill picker row")?;
    Ok(())
}

#[cfg(test)]
mod tests;
