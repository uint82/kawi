use std::time::Instant;

use anyhow::Result;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use kawi_editor::Viewport;
use kawi_tui::frame::Rect;

use super::layout::PickerModal;
use crate::app::App;
use crate::mouse::{horizontal_wheel_delta, horizontal_wheel_page, wheel_delta};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum PickerMouseAction {
    Click(usize),
    ScrollResults(isize),
    ScrollResultsHorizontal { delta: isize, page: bool },
    ScrollPreview(isize),
    ScrollPreviewHorizontal { delta: isize, page: bool },
}

pub(in crate::app) fn picker_mouse_action(
    mouse: &MouseEvent,
    results: Rect,
    preview: Option<Rect>,
) -> Option<PickerMouseAction> {
    let column = usize::from(mouse.column);
    let row = usize::from(mouse.row);
    if results.contains(column, row) {
        return match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                Some(PickerMouseAction::Click(row - results.y))
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                wheel_delta(mouse).map(PickerMouseAction::ScrollResults)
            }
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                horizontal_wheel_delta(mouse).map(|delta| {
                    PickerMouseAction::ScrollResultsHorizontal {
                        delta,
                        page: horizontal_wheel_page(mouse),
                    }
                })
            }
            _ => None,
        };
    }
    if preview.is_some_and(|rect| rect.contains(column, row)) {
        return match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                wheel_delta(mouse).map(PickerMouseAction::ScrollPreview)
            }
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                horizontal_wheel_delta(mouse).map(|delta| {
                    PickerMouseAction::ScrollPreviewHorizontal {
                        delta,
                        page: horizontal_wheel_page(mouse),
                    }
                })
            }
            _ => None,
        };
    }
    None
}

impl App {
    pub(in crate::app) fn handle_picker_mouse(&mut self, mouse: MouseEvent) -> Result<bool> {
        let viewport = Viewport::new(
            self.screen_height.saturating_sub(2).max(1),
            self.screen_width.max(1),
        );
        self.sync_active_picker_view(&viewport);
        let Some(layout) = self.active_picker_layout(&viewport) else {
            return Ok(false);
        };
        match layout.modal {
            PickerModal::Main => {
                self.handle_main_picker_mouse(mouse, layout.results, layout.preview)
            }
            PickerModal::Symbol => {
                self.handle_symbol_picker_mouse(mouse, layout.results, layout.preview)
            }
        }
    }

    fn handle_main_picker_mouse(
        &mut self,
        mouse: MouseEvent,
        results: Rect,
        preview: Option<Rect>,
    ) -> Result<bool> {
        match picker_mouse_action(&mouse, results, preview) {
            Some(PickerMouseAction::Click(offset)) => {
                let click = self
                    .picker
                    .as_mut()
                    .and_then(|session| session.click_row(offset, Instant::now()));
                if let Some((row, true)) = click {
                    let Some(session) = self.picker.take() else {
                        return Ok(false);
                    };
                    return self.activate_picker_row(session, row);
                }
            }
            Some(PickerMouseAction::ScrollResults(delta)) => {
                if let Some(session) = self.picker.as_mut() {
                    session.scroll_view(delta);
                }
            }
            Some(PickerMouseAction::ScrollResultsHorizontal { delta, page }) => {
                if let Some(session) = self.picker.as_mut() {
                    session.scroll_view_horizontal(delta, page);
                }
            }
            Some(PickerMouseAction::ScrollPreview(delta)) => {
                if let Some(preview) = self.picker_preview.as_mut() {
                    preview.scroll_view(delta, Instant::now());
                }
            }
            Some(PickerMouseAction::ScrollPreviewHorizontal { delta, page }) => {
                if let Some(preview) = self.picker_preview.as_mut() {
                    preview.scroll_horizontal(delta, page);
                }
            }
            None => {}
        }
        Ok(false)
    }
}

#[cfg(test)]
#[path = "mouse_tests.rs"]
mod tests;
