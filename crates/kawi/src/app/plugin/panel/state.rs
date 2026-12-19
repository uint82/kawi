use kawi_plugin::{
    sanitize, PanelLine, PanelOpenParams, PanelParams, PanelUpdateParams, RpcError, PANEL_NOT_FOUND,
};
use kawi_tui::frame::PluginPanelLine;

use super::super::style::frame_style;

#[derive(Default)]
pub(crate) struct PluginPanels {
    active: Vec<ActivePanel>,
}

struct ActivePanel {
    id: u64,
    plugin: String,
    title: String,
    status: String,
    lines: Vec<PluginPanelLine>,
    requested_height: usize,
    offset: usize,
    focused: bool,
}

impl ActivePanel {
    fn matches(&self, plugin: &str, id: u64) -> bool {
        self.id == id && self.plugin == plugin
    }
}

#[cfg(test)]
pub(crate) struct PanelView<'a> {
    pub(crate) title: &'a str,
    pub(crate) status: &'a str,
    pub(crate) lines: &'a [PluginPanelLine],
    pub(crate) focused: bool,
}

#[cfg(test)]
fn panel_view(panel: &ActivePanel) -> PanelView<'_> {
    PanelView {
        title: &panel.title,
        status: &panel.status,
        lines: &panel.lines,
        focused: panel.focused,
    }
}

pub(crate) struct PanelState<'a> {
    pub(crate) id: u64,
    pub(crate) title: &'a str,
    pub(crate) status: &'a str,
    pub(crate) lines: &'a [PluginPanelLine],
    pub(crate) focused: bool,
    pub(crate) requested_height: usize,
}

impl PluginPanels {
    pub(crate) fn open_with_id(&mut self, plugin: &str, params: PanelOpenParams, id: u64) {
        self.active.push(ActivePanel {
            id,
            plugin: plugin.to_string(),
            title: sanitize(&params.title),
            status: params.status.as_deref().map(sanitize).unwrap_or_default(),
            lines: convert_lines(params.lines),
            requested_height: clamp_height(params.height),
            offset: 0,
            focused: params.focus,
        });
        if params.focus {
            self.keep_only_focused(Some(id));
        }
    }

    pub(crate) fn update(
        &mut self,
        plugin: &str,
        params: PanelUpdateParams,
    ) -> Result<(), RpcError> {
        let panel = self.entry_mut(plugin, params.panel)?;
        if let Some(title) = params.title {
            panel.title = sanitize(&title);
        }
        if let Some(status) = params.status {
            panel.status = sanitize(&status);
        }
        if let Some(height) = params.height {
            panel.requested_height = clamp_height(Some(height));
        }
        if let Some(lines) = params.lines {
            panel.lines = convert_lines(lines);
        }
        Ok(())
    }

    pub(crate) fn close(&mut self, plugin: &str, params: PanelParams) -> Result<(), RpcError> {
        let index = self
            .active
            .iter()
            .position(|panel| panel.matches(plugin, params.panel))
            .ok_or_else(|| RpcError::new(PANEL_NOT_FOUND, "unknown panel"))?;
        self.active.remove(index);
        Ok(())
    }

    pub(crate) fn remove_plugin(&mut self, plugin: &str) -> bool {
        let before = self.active.len();
        self.active.retain(|panel| panel.plugin != plugin);
        before != self.active.len()
    }

    pub(crate) fn focus_id(&mut self, id: u64) -> bool {
        if !self.active.iter().any(|panel| panel.id == id) {
            return false;
        }
        self.keep_only_focused(Some(id));
        true
    }

    pub(crate) fn close_id(&mut self, id: u64) -> bool {
        let before = self.active.len();
        self.active.retain(|panel| panel.id != id);
        before != self.active.len()
    }

    pub(crate) fn unfocus(&mut self) -> bool {
        let changed = self.active.iter().any(|panel| panel.focused);
        self.keep_only_focused(None);
        changed
    }

    pub(crate) fn unfocus_id(&mut self, id: u64) -> bool {
        let Some(panel) = self.active.iter_mut().find(|panel| panel.id == id) else {
            return false;
        };
        std::mem::replace(&mut panel.focused, false)
    }

    pub(crate) fn is_focused(&self) -> bool {
        self.active.iter().any(|panel| panel.focused)
    }

    pub(crate) fn focused_id(&self) -> Option<u64> {
        self.active
            .iter()
            .find(|panel| panel.focused)
            .map(|panel| panel.id)
    }

    pub(crate) fn primary_id(&self) -> Option<u64> {
        self.focused_id()
            .or_else(|| self.active.last().map(|panel| panel.id))
    }

    #[cfg(test)]
    pub(crate) fn clamped_offset(&self, viewport: usize) -> usize {
        let Some(id) = self.primary_id() else {
            return 0;
        };
        self.clamped_offset_for(id, viewport)
    }

    pub(crate) fn clamped_offset_for(&self, id: u64, viewport: usize) -> usize {
        self.active
            .iter()
            .find(|panel| panel.id == id)
            .map(|panel| panel.offset.min(max_offset(panel.lines.len(), viewport)))
            .unwrap_or(0)
    }

    pub(crate) fn clamp_offset_for(&mut self, id: Option<u64>, viewport: usize) {
        for panel in &mut self.active {
            if id.is_none_or(|id| panel.id == id) {
                panel.offset = panel.offset.min(max_offset(panel.lines.len(), viewport));
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn scroll(&mut self, delta: isize, viewport: usize) {
        if let Some(id) = self.primary_id() {
            self.scroll_for(id, delta, viewport);
        }
    }

    pub(crate) fn scroll_for(&mut self, id: u64, delta: isize, viewport: usize) {
        let Some(panel) = self.active.iter_mut().find(|panel| panel.id == id) else {
            return;
        };
        let offset = panel.offset.min(max_offset(panel.lines.len(), viewport));
        panel.offset = if delta.is_negative() {
            offset.saturating_sub(delta.unsigned_abs())
        } else {
            offset.saturating_add(delta as usize)
        }
        .min(max_offset(panel.lines.len(), viewport));
    }

    pub(crate) fn scroll_page_for(&mut self, id: u64, pages: isize, viewport: usize) {
        let page = viewport.max(1);
        self.scroll_for(id, pages.saturating_mul(page as isize), viewport);
    }

    pub(crate) fn scroll_start_for(&mut self, id: u64) {
        if let Some(panel) = self.active.iter_mut().find(|panel| panel.id == id) {
            panel.offset = 0;
        }
    }

    #[cfg(test)]
    pub(crate) fn scroll_end(&mut self, viewport: usize) {
        if let Some(id) = self.primary_id() {
            self.scroll_end_for(id, viewport);
        }
    }

    pub(crate) fn scroll_end_for(&mut self, id: u64, viewport: usize) {
        if let Some(panel) = self.active.iter_mut().find(|panel| panel.id == id) {
            panel.offset = max_offset(panel.lines.len(), viewport);
        }
    }

    #[cfg(test)]
    pub(crate) fn active(&self) -> Option<PanelView<'_>> {
        let id = self.primary_id()?;
        self.active
            .iter()
            .find(|panel| panel.id == id)
            .map(panel_view)
    }

    pub(crate) fn active_id(&self) -> Option<u64> {
        self.primary_id()
    }

    pub(crate) fn states(&self) -> impl Iterator<Item = PanelState<'_>> {
        self.active.iter().map(|panel| PanelState {
            id: panel.id,
            title: &panel.title,
            status: &panel.status,
            lines: &panel.lines,
            focused: panel.focused,
            requested_height: panel.requested_height,
        })
    }

    fn keep_only_focused(&mut self, id: Option<u64>) {
        for panel in &mut self.active {
            panel.focused = Some(panel.id) == id;
        }
    }

    fn entry_mut(&mut self, plugin: &str, id: u64) -> Result<&mut ActivePanel, RpcError> {
        self.active
            .iter_mut()
            .find(|panel| panel.matches(plugin, id))
            .ok_or_else(|| RpcError::new(PANEL_NOT_FOUND, "unknown panel"))
    }
}

fn convert_lines(lines: Vec<PanelLine>) -> Vec<PluginPanelLine> {
    lines
        .into_iter()
        .map(|line| PluginPanelLine {
            text: sanitize(&line.text),
            style: line.style.map(frame_style),
        })
        .collect()
}

fn clamp_height(height: Option<u32>) -> usize {
    height
        .unwrap_or(kawi_plugin::DEFAULT_PLUGIN_PANEL_HEIGHT)
        .clamp(
            kawi_plugin::MIN_PLUGIN_PANEL_HEIGHT,
            kawi_plugin::MAX_PLUGIN_PANEL_HEIGHT,
        ) as usize
}

fn max_offset(lines: usize, viewport: usize) -> usize {
    lines.saturating_sub(viewport)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn open_params(focus: bool) -> PanelOpenParams {
        serde_json::from_value(json!({
            "title": "Index",
            "status": "running",
            "height": 8,
            "focus": focus,
            "lines": [{"text": "one"}, {"text": "two", "style": "success"}],
        }))
        .unwrap()
    }

    #[test]
    fn opens_multiple_panels_without_replacing_the_owner() {
        let mut panels = PluginPanels::default();
        panels.open_with_id("first", open_params(true), 1);
        panels.open_with_id("second", open_params(false), 2);
        assert_eq!(panels.states().count(), 2);
        assert_eq!(panels.primary_id(), Some(1));
        assert!(panels
            .update(
                "second",
                serde_json::from_value(json!({"panel": 1, "title": "x"})).unwrap()
            )
            .is_err());
    }

    #[test]
    fn updates_only_the_owner() {
        let mut panels = PluginPanels::default();
        panels.open_with_id("first", open_params(false), 1);
        let params: PanelUpdateParams = serde_json::from_value(json!({
            "panel": 1,
            "title": "Done",
            "lines": [{"text": "ok"}],
        }))
        .unwrap();
        panels.update("first", params.clone()).unwrap();
        let error = panels.update("second", params).unwrap_err();
        assert_eq!(error.code, kawi_plugin::PANEL_NOT_FOUND);
    }

    #[test]
    fn scrolling_stays_inside_the_content() {
        let mut panels = PluginPanels::default();
        panels.open_with_id("first", open_params(false), 1);
        panels.scroll_end(1);
        assert_eq!(panels.clamped_offset(1), 1);
        panels.scroll(10, 1);
        assert_eq!(panels.clamped_offset(1), 1);
        panels.scroll(-10, 1);
        assert_eq!(panels.clamped_offset(1), 0);
    }

    #[test]
    fn removes_panels_when_the_plugin_stops() {
        let mut panels = PluginPanels::default();
        panels.open_with_id("first", open_params(false), 1);
        assert!(!panels.remove_plugin("second"));
        assert!(panels.remove_plugin("first"));
        assert!(panels.active_id().is_none());
    }
}
