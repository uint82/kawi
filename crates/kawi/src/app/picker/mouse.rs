use std::time::Instant;

use anyhow::Result;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use kawi_editor::Viewport;
use kawi_tui::frame::Rect;

use super::layout::PickerModal;
use crate::app::App;
use crate::mouse::wheel_delta;

pub(in crate::app) enum PickerMouseAction {
    Click(usize),
    Scroll(isize),
}

pub(in crate::app) fn picker_mouse_action(
    mouse: &MouseEvent,
    results: Rect,
) -> Option<PickerMouseAction> {
    let column = usize::from(mouse.column);
    let row = usize::from(mouse.row);
    if !results.contains(column, row) {
        return None;
    }
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => Some(PickerMouseAction::Click(row - results.y)),
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            wheel_delta(mouse).map(PickerMouseAction::Scroll)
        }
        _ => None,
    }
}

impl App {
    pub(in crate::app) fn handle_picker_mouse(&mut self, mouse: MouseEvent) -> Result<bool> {
        let viewport = Viewport::new(
            self.screen_height.saturating_sub(2).max(1),
            self.screen_width.max(1),
        );
        self.sync_active_picker_height(&viewport);
        let Some(layout) = self.active_picker_layout(&viewport) else {
            return Ok(false);
        };
        match layout.modal {
            PickerModal::Main => self.handle_main_picker_mouse(mouse, layout.results),
            PickerModal::Symbol => self.handle_symbol_picker_mouse(mouse, layout.results),
        }
    }

    fn handle_main_picker_mouse(&mut self, mouse: MouseEvent, results: Rect) -> Result<bool> {
        match picker_mouse_action(&mouse, results) {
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
            Some(PickerMouseAction::Scroll(delta)) => {
                if let Some(session) = self.picker.as_mut() {
                    session.scroll_view(delta);
                }
            }
            None => {}
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::picker::PickerSession;
    use crate::keymap::Flavor;
    use crate::test_support::temp_dir;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use kawi_buffer::Buffer;
    use kawi_tui::picker_layout;
    use std::path::PathBuf;

    fn mouse(kind: MouseEventKind, column: usize, row: usize) -> MouseEvent {
        MouseEvent {
            kind,
            column: column as u16,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn click(app: &mut App, column: usize, row: usize) {
        app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), column, row))
            .expect("click");
    }

    fn scroll(app: &mut App, kind: MouseEventKind, column: usize, row: usize) {
        app.handle_mouse(mouse(kind, column, row)).expect("scroll");
    }

    fn files_app_with_files(root: PathBuf, files: Vec<String>) -> App {
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        app.picker = Some(PickerSession::test_files(root, files));
        app.set_screen_size(80, 24);
        app
    }

    fn files_app(root: PathBuf, count: usize) -> App {
        let files = (0..count)
            .map(|index| format!("file-{index:02}.txt"))
            .collect();
        files_app_with_files(root, files)
    }

    fn results_rect(app: &App) -> Rect {
        let viewport = Viewport::new(22, 80);
        app.active_picker_layout(&viewport).expect("layout").results
    }

    #[test]
    fn clicking_a_result_selects_it_without_opening() {
        let root = temp_dir("picker_click");
        let mut app = files_app(root.clone(), 3);
        let results = results_rect(&app);
        click(&mut app, results.x + 1, results.y + 1);
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().selected(), Some(1));
        assert!(!app.editor.has_file());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn clicking_maps_through_the_current_view_top() {
        let root = temp_dir("picker_click_top");
        let mut app = files_app(root.clone(), 50);
        app.picker
            .as_mut()
            .expect("picker")
            .handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        let results = results_rect(&app);
        click(&mut app, results.x + 1, results.y + 1);
        let session = app.picker.as_ref().expect("picker remains open");
        assert!(session.picker().view_top() > 0);
        assert_eq!(
            session.picker().selected(),
            Some(session.picker().view_top() + 1)
        );
        assert_ne!(session.picker().selected(), Some(49));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn double_clicking_a_result_opens_it() {
        let root = temp_dir("picker_double_click");
        std::fs::write(root.join("alpha.txt"), "alpha\n").expect("write");
        let mut app = files_app_with_files(
            root.clone(),
            vec!["alpha.txt".to_string(), "beta.txt".to_string()],
        );
        let results = results_rect(&app);
        click(&mut app, results.x + 1, results.y);
        click(&mut app, results.x + 1, results.y);
        assert!(app.picker.is_none());
        assert!(app.editor.has_file());
        assert!(app.editor.filename().ends_with("alpha.txt"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn clicking_a_different_row_does_not_open() {
        let root = temp_dir("picker_different_row");
        std::fs::write(root.join("alpha.txt"), "alpha\n").expect("write");
        std::fs::write(root.join("beta.txt"), "beta\n").expect("write");
        let mut app = files_app_with_files(
            root.clone(),
            vec!["alpha.txt".to_string(), "beta.txt".to_string()],
        );
        let results = results_rect(&app);
        click(&mut app, results.x + 1, results.y);
        click(&mut app, results.x + 1, results.y + 1);
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().selected(), Some(1));
        assert!(!app.editor.has_file());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn failed_double_click_keeps_the_picker_open() {
        let root = temp_dir("picker_failed_open");
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        app.picker = Some(PickerSession::buffers(
            root.clone(),
            vec![(999, "gone".to_string())],
        ));
        app.set_screen_size(80, 24);
        let results = results_rect(&app);
        click(&mut app, results.x + 1, results.y);
        click(&mut app, results.x + 1, results.y);
        assert!(app.picker.is_some());
        assert!(!app.editor.has_file());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn wheel_scrolls_results_and_clamps_the_selection() {
        let root = temp_dir("picker_wheel");
        let mut app = files_app(root.clone(), 50);
        let results = results_rect(&app);
        scroll(
            &mut app,
            MouseEventKind::ScrollDown,
            results.x + 1,
            results.y + 1,
        );
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().view_top(), 3);
        assert_eq!(session.picker().selected(), Some(3));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn wheel_outside_results_does_not_scroll_the_picker() {
        let root = temp_dir("picker_wheel_outside");
        let mut app = files_app(root.clone(), 50);
        app.handle_resize(80, 24).expect("resize");
        let viewport = Viewport::new(22, 80);
        let layout = picker_layout::layout(picker_layout::area(&viewport), true);
        let preview = layout.preview.expect("preview");
        let points = [
            (layout.prompt.x + 1, layout.prompt.y),
            (preview.x + 1, preview.y),
            (layout.footer.x + 1, layout.footer.y),
            (0, 0),
        ];
        for (column, row) in points {
            scroll(&mut app, MouseEventKind::ScrollDown, column, row);
            let session = app.picker.as_ref().expect("picker remains open");
            assert_eq!(session.picker().view_top(), 0);
            assert_eq!(session.picker().selected(), Some(0));
        }
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn horizontal_wheel_does_not_scroll_the_picker() {
        let root = temp_dir("picker_horizontal_wheel");
        let mut app = files_app(root.clone(), 50);
        let results = results_rect(&app);
        scroll(
            &mut app,
            MouseEventKind::ScrollRight,
            results.x + 1,
            results.y + 1,
        );
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().view_top(), 0);
        assert_eq!(session.picker().selected(), Some(0));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn clicking_outside_results_does_not_move_the_editor_cursor() {
        let root = temp_dir("picker_click_outside");
        let mut app = App::new(Buffer::from_string("one\ntwo\n"), Flavor::Vim);
        app.picker = Some(PickerSession::test_files(
            root.clone(),
            vec!["alpha.txt".to_string()],
        ));
        app.set_screen_size(80, 24);
        let before = (app.editor.row(), app.editor.col());
        assert!(app.pane_at(1, 10).is_some());
        click(&mut app, 1, 10);
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().selected(), Some(0));
        assert_eq!((app.editor.row(), app.editor.col()), before);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn clicking_over_the_explorer_does_not_focus_it() {
        let root = temp_dir("picker_explorer");
        std::fs::write(root.join("alpha.txt"), "alpha\n").expect("write");
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        app.set_screen_size(80, 24);
        app.explorer.set_enabled(true);
        app.explorer.open(root.clone());
        app.explorer.focus_editor();
        app.picker = Some(PickerSession::test_files(
            root.clone(),
            vec!["alpha.txt".to_string()],
        ));
        let rect = app.explorer_rect().expect("explorer rect");
        click(&mut app, rect.x + 1, rect.y + 1);
        assert!(!app.explorer.is_focused());
        let session = app.picker.as_ref().expect("picker remains open");
        assert_eq!(session.picker().selected(), Some(0));
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}
