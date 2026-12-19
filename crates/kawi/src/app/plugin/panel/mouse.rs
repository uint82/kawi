use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use crate::app::App;
use crate::mouse::wheel_delta;

impl App {
    pub(crate) fn handle_plugin_panel_mouse(&mut self, mouse: MouseEvent) -> Option<bool> {
        if self.pager.is_some() {
            return None;
        }
        let column = usize::from(mouse.column);
        let row = usize::from(mouse.row);
        let hit = self.plugin_panel.states().find_map(|panel| {
            let rect = self.plugin_panel_rect_for(panel.id)?;
            rect.contains(column, row).then_some((panel.id, rect))
        })?;
        let (id, rect) = hit;
        if let Some(delta) = wheel_delta(&mouse) {
            let viewport = rect.height.saturating_sub(1).max(1);
            self.plugin_panel.scroll_for(id, delta, viewport);
            return Some(false);
        }
        if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
            self.focus_plugin_panel_id(id);
            return Some(false);
        }
        None
    }
}
