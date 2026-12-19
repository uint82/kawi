use kawi_tui::frame::{PluginPanel, Rect};

use super::super::super::App;
use kawi_plugin::MIN_PLUGIN_PANEL_HEIGHT;

const MIN_EDITOR_ROWS: usize = 4;

impl App {
    pub(crate) fn plugin_panel_height(&self) -> usize {
        self.plugin_panel_rects()
            .iter()
            .map(|(_, rect)| rect.height)
            .sum()
    }

    pub(crate) fn plugin_panel_rect(&self) -> Option<Rect> {
        let id = self.plugin_panel.primary_id()?;
        self.plugin_panel_rect_for(id)
    }

    pub(crate) fn plugin_panel_rect_for(&self, id: u64) -> Option<Rect> {
        self.plugin_panel_rects()
            .into_iter()
            .find_map(|(panel, rect)| (panel == id).then_some(rect))
    }

    #[cfg(test)]
    pub(crate) fn plugin_panel_view(&self) -> Option<PluginPanel<'_>> {
        let rect = self.plugin_panel_rect()?;
        let panel = self.plugin_panel.active()?;
        let viewport = rect.height.saturating_sub(1).max(1);
        Some(PluginPanel {
            rect,
            title: panel.title,
            status: panel.status,
            focused: panel.focused,
            lines: panel.lines,
            offset: self.plugin_panel.clamped_offset(viewport),
        })
    }

    pub(crate) fn plugin_panel_views(&self) -> Vec<PluginPanel<'_>> {
        let rects = self.plugin_panel_rects();
        self.plugin_panel
            .states()
            .filter_map(|state| {
                let rect = rects
                    .iter()
                    .find_map(|(id, rect)| (*id == state.id).then_some(*rect))?;
                let viewport = rect.height.saturating_sub(1).max(1);
                Some(PluginPanel {
                    rect,
                    title: state.title,
                    status: state.status,
                    focused: state.focused,
                    lines: state.lines,
                    offset: self.plugin_panel.clamped_offset_for(state.id, viewport),
                })
            })
            .collect()
    }

    pub(crate) fn focus_plugin_panel(&mut self) -> bool {
        let Some(id) = self.plugin_panel.primary_id() else {
            return false;
        };
        self.focus_plugin_panel_id(id)
    }

    pub(crate) fn focus_plugin_panel_id(&mut self, id: u64) -> bool {
        if self.plugin_panel_rect_for(id).is_none() {
            return false;
        }
        self.cancel_pending_input();
        self.clear_focus();
        self.plugin_panel.focus_id(id)
    }

    pub(crate) fn unfocus_plugin_panel(&mut self) -> bool {
        if !self.plugin_panel.unfocus() {
            return false;
        }
        self.reveal_cursor();
        true
    }

    pub(crate) fn close_plugin_panel(&mut self) -> bool {
        let Some(id) = self
            .plugin_panel
            .focused_id()
            .or_else(|| self.plugin_panel.primary_id())
        else {
            return false;
        };
        if !self.plugin_panel.close_id(id) {
            return false;
        }
        self.plugin_ui.release_handle(id);
        self.sync_plugin_panel_size();
        true
    }

    pub(crate) fn sync_plugin_panel_size(&mut self) {
        let rects = self.plugin_panel_rects();
        if rects.is_empty() {
            self.plugin_panel.unfocus();
        }
        for (id, rect) in &rects {
            self.plugin_panel
                .clamp_offset_for(Some(*id), rect.height.saturating_sub(1).max(1));
        }
        if let Some(focused) = self.plugin_panel.focused_id() {
            if !rects.iter().any(|(id, _)| *id == focused) {
                self.plugin_panel.unfocus_id(focused);
            }
        }
        self.sync_terminal_panel_size();
    }

    pub(crate) fn close_plugin_panel_if_unfit(&mut self) {
        if self.plugin_panel_rects().is_empty() {
            self.plugin_panel.unfocus();
        }
    }

    fn plugin_panel_rects(&self) -> Vec<(u64, Rect)> {
        let panels: Vec<(u64, usize)> = self
            .plugin_panel
            .states()
            .map(|panel| (panel.id, panel.requested_height))
            .collect();
        if panels.is_empty() {
            return Vec::new();
        }
        let task_height = self.task.panel_height(self.screen_height);
        let terminal_height = self.terminal.panel_height(self.screen_height, task_height);
        let available = self
            .screen_height
            .saturating_sub(1)
            .saturating_sub(task_height)
            .saturating_sub(terminal_height)
            .saturating_sub(MIN_EDITOR_ROWS);
        if available < MIN_PLUGIN_PANEL_HEIGHT as usize {
            return Vec::new();
        }
        let width = self
            .screen_width
            .saturating_sub(self.explorer_width())
            .saturating_sub(self.terminal_panel_width())
            .saturating_sub(self.debug_panel_width());
        if width == 0 {
            return Vec::new();
        }
        let mut heights = Vec::new();
        let mut remaining = available;
        let mut total = 0;
        for (id, requested) in panels {
            if remaining < MIN_PLUGIN_PANEL_HEIGHT as usize {
                break;
            }
            let height = requested.min(remaining);
            heights.push((id, height));
            remaining -= height;
            total += height;
        }
        if total == 0 {
            return Vec::new();
        }
        let x = self.explorer_width();
        let bottom = self
            .screen_height
            .saturating_sub(1)
            .saturating_sub(terminal_height)
            .saturating_sub(task_height);
        let mut y = bottom.saturating_sub(total);
        heights
            .into_iter()
            .map(|(id, height)| {
                let rect = Rect::new(x, y, width, height);
                y = y.saturating_add(height);
                (id, rect)
            })
            .collect()
    }
}
