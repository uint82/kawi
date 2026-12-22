use kawi_editor::Viewport;
use kawi_tui::frame::Rect;
use kawi_tui::picker_layout;

use crate::app::preview;
use crate::app::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum PickerModal {
    Main,
    Symbol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) struct ActivePickerLayout {
    pub(in crate::app) modal: PickerModal,
    pub(in crate::app) preview_enabled: bool,
    pub(in crate::app) results: Rect,
    pub(in crate::app) preview: Option<Rect>,
}

impl App {
    pub(in crate::app) fn active_picker_layout(
        &self,
        viewport: &Viewport,
    ) -> Option<ActivePickerLayout> {
        let (modal, preview_enabled) = self.active_picker()?;
        let layout = picker_layout::layout(picker_layout::area(viewport), preview_enabled);
        Some(ActivePickerLayout {
            modal,
            preview_enabled,
            results: layout.results,
            preview: layout.preview,
        })
    }

    pub(in crate::app) fn sync_active_picker_height(&mut self, viewport: &Viewport) {
        let Some(layout) = self.active_picker_layout(viewport) else {
            return;
        };
        let preview_height = preview_body_height(layout.preview);
        match layout.modal {
            PickerModal::Main => {
                if let Some(session) = self.picker.as_mut() {
                    session.picker.set_view_height(layout.results.height);
                }
                if let Some(preview) = self.picker_preview.as_mut() {
                    preview.set_view_height(preview_height);
                }
            }
            PickerModal::Symbol => {
                if let Some(session) = self.symbol_picker.as_mut() {
                    session.set_view_height(layout.results.height);
                    session.set_preview_height(preview_height);
                }
            }
        }
    }

    fn active_picker(&self) -> Option<(PickerModal, bool)> {
        if self
            .plugin_settings
            .as_ref()
            .is_some_and(|settings| settings.picker().is_some())
        {
            return None;
        }
        if self.symbol_picker.is_some() {
            return Some((PickerModal::Symbol, true));
        }
        let session = self.picker.as_ref()?;
        Some((
            PickerModal::Main,
            preview::has_file_preview(session.picker().kind()),
        ))
    }
}

fn preview_body_height(preview: Option<Rect>) -> usize {
    preview.map_or(0, |rect| rect.height.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::picker::PickerSession;
    use crate::app::plugin::PluginSettingsUi;
    use crate::keymap::Flavor;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use kawi_buffer::Buffer;
    use std::path::PathBuf;

    fn init() -> App {
        App::new(Buffer::from_string(""), Flavor::Vim)
    }

    fn files_app(count: usize) -> App {
        let mut app = init();
        let buffers = (0..count)
            .map(|index| (index, format!("file-{index:02}.txt")))
            .collect();
        app.picker = Some(PickerSession::buffers(PathBuf::new(), buffers));
        app
    }

    fn screen_viewport(width: usize, height: usize) -> Viewport {
        Viewport::new(height.saturating_sub(2).max(1), width)
    }

    #[test]
    fn active_picker_layout_uses_the_preview_flag_and_results_rect() {
        let app = files_app(10);
        let viewport = screen_viewport(80, 24);
        let layout = app.active_picker_layout(&viewport).expect("layout");
        assert_eq!(layout.modal, PickerModal::Main);
        assert!(layout.preview_enabled);
        assert_eq!(
            layout.results,
            picker_layout::layout(picker_layout::area(&viewport), true).results
        );
    }

    #[test]
    fn active_picker_layout_exposes_the_preview_rect() {
        let app = files_app(10);
        let viewport = screen_viewport(80, 24);
        let layout = app.active_picker_layout(&viewport).expect("layout");
        let expected = picker_layout::layout(picker_layout::area(&viewport), true).preview;
        assert_eq!(layout.preview, expected);
    }

    #[test]
    fn preview_body_height_excludes_the_title_row() {
        let rect = Rect::new(0, 0, 20, 12);
        assert_eq!(preview_body_height(Some(rect)), 11);
    }

    #[test]
    fn preview_body_height_is_zero_without_a_preview() {
        assert_eq!(preview_body_height(None), 0);
    }

    #[test]
    fn preview_body_height_is_zero_for_a_single_row_preview() {
        let rect = Rect::new(0, 0, 20, 1);
        assert_eq!(preview_body_height(Some(rect)), 0);
    }

    #[test]
    fn main_picker_without_a_preview_reports_preview_disabled() {
        let mut app = init();
        app.picker = Some(PickerSession::git_branches(
            PathBuf::new(),
            Vec::new(),
            None,
        ));
        let viewport = screen_viewport(80, 24);
        let layout = app.active_picker_layout(&viewport).expect("layout");
        assert!(!layout.preview_enabled);
        assert!(layout.preview.is_none());
    }

    #[test]
    fn plugin_settings_hide_the_active_picker_layout() {
        let mut app = files_app(10);
        app.plugin_settings = Some(PluginSettingsUi::plugins(vec![("demo".to_string(), 0)]));
        let viewport = screen_viewport(80, 24);
        assert!(app.active_picker_layout(&viewport).is_none());
    }

    #[test]
    fn resizing_updates_the_active_picker_view_before_the_next_frame() {
        let mut app = files_app(100);
        app.handle_resize(80, 24).expect("resize");
        let large = screen_viewport(80, 24);
        app.picker
            .as_mut()
            .expect("main picker")
            .handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        let rows = app
            .picker
            .as_ref()
            .expect("main picker")
            .picker()
            .rows()
            .len();
        app.sync_active_picker_height(&large);
        let large_height = app
            .active_picker_layout(&large)
            .expect("large layout")
            .results
            .height;
        assert_eq!(
            app.picker.as_ref().expect("picker").picker().view_top(),
            rows - large_height
        );

        app.handle_resize(60, 12).expect("resize");
        let small = screen_viewport(60, 12);
        app.sync_active_picker_height(&small);
        let small_height = app
            .active_picker_layout(&small)
            .expect("small layout")
            .results
            .height;
        assert!(small_height < large_height);
        assert_eq!(
            app.picker.as_ref().expect("picker").picker().view_top(),
            rows - small_height
        );
    }
}
