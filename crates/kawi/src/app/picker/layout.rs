use kawi_editor::Viewport;
use kawi_picker::Picker;
use kawi_tui::frame::Rect;
use kawi_tui::icons::ICON_CELLS;
use kawi_tui::picker_layout;
use kawi_tui::text::{display_width, line_number_gutter_width, sanitize_text};

use crate::app::frame::picker_row_icon;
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

    pub(in crate::app) fn sync_active_picker_view(&mut self, viewport: &Viewport) {
        let Some(layout) = self.active_picker_layout(viewport) else {
            return;
        };
        let preview_height = preview_body_height(layout.preview);
        let icons = self.icons;
        let tabstop = self.editor.tabstop();
        match layout.modal {
            PickerModal::Main => {
                if let Some(session) = self.picker.as_mut() {
                    let max_left = picker_max_left(session.picker(), icons, layout.results.width);
                    session.picker.set_view_height(layout.results.height);
                    session
                        .picker
                        .set_view_width(layout.results.width, max_left);
                }
                if let Some(preview) = self.picker_preview.as_mut() {
                    let text_width = preview_text_width(layout.preview, preview.total_lines());
                    preview.set_view_height(preview_height);
                    preview.set_view_width(text_width, tabstop);
                }
            }
            PickerModal::Symbol => {
                if let Some(session) = self.symbol_picker.as_mut() {
                    let max_left =
                        symbol_picker_max_left(session.picker(), icons, layout.results.width);
                    session.set_view_height(layout.results.height);
                    session.set_view_width(layout.results.width, max_left);
                    session.set_preview_height(preview_height);
                    let text_width =
                        preview_text_width(layout.preview, session.preview_state().total_lines());
                    session.set_preview_width(text_width, tabstop);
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

fn picker_max_left(picker: &Picker, icons: bool, width: usize) -> usize {
    let kind = picker.kind();
    max_left(
        picker.rows().iter().map(|row| {
            (
                picker_row_icon(kind, row, icons).is_some(),
                row.display.as_str(),
                row.secondary.as_deref(),
            )
        }),
        width,
    )
}

fn symbol_picker_max_left(picker: &Picker, icons: bool, width: usize) -> usize {
    max_left(
        picker
            .rows()
            .iter()
            .map(|row| (icons, row.display.as_str(), row.secondary.as_deref())),
        width,
    )
}

fn max_left<'a>(
    rows: impl Iterator<Item = (bool, &'a str, Option<&'a str>)>,
    width: usize,
) -> usize {
    if width == 0 {
        return 0;
    }
    rows.map(|(has_icon, primary, detail)| {
        let icon_width = if has_icon && width >= ICON_CELLS {
            ICON_CELLS
        } else {
            0
        };
        let text_width = width.saturating_sub(icon_width);
        let primary = sanitize_text(primary);
        let detail = detail.map(sanitize_text);
        let content_width =
            display_width(&primary).saturating_add(detail.as_deref().map_or(0, display_width));
        content_width.saturating_sub(text_width)
    })
    .max()
    .unwrap_or(0)
}

fn preview_body_height(preview: Option<Rect>) -> usize {
    preview.map_or(0, |rect| rect.height.saturating_sub(1))
}

fn preview_text_width(preview: Option<Rect>, total_lines: usize) -> usize {
    preview.map_or(0, |rect| {
        rect.width
            .saturating_sub(line_number_gutter_width(total_lines))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::picker::PickerSession;
    use crate::app::plugin::PluginSettingsUi;
    use crate::keymap::Flavor;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use kawi_buffer::Buffer;
    use kawi_picker::PickerRow;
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
    fn preview_text_width_excludes_the_line_number_gutter() {
        let rect = Rect::new(0, 0, 20, 12);
        assert_eq!(preview_text_width(Some(rect), 100), 16);
        assert_eq!(preview_text_width(Some(rect), 9), 18);
        assert_eq!(preview_text_width(None, 100), 0);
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

    fn wide_row(display: &str, detail: Option<&str>) -> PickerRow {
        PickerRow {
            display: display.to_string(),
            path: "main.rs".to_string(),
            line: None,
            column: None,
            buffer: None,
            secondary: detail.map(str::to_string),
            deprecated: false,
            id: None,
        }
    }

    #[test]
    fn max_left_measures_primary_plus_detail_and_accounts_for_icons() {
        let rows = [(true, "abcdefghij", Some("  xy")), (false, "abc", None)];
        assert_eq!(max_left(rows.into_iter(), 8), 8);
    }

    #[test]
    fn max_left_is_zero_for_a_zero_width_view() {
        assert_eq!(max_left([(true, "abcdefghij", None)].into_iter(), 0), 0);
    }

    #[test]
    fn max_left_ignores_an_icon_when_it_does_not_fit() {
        assert_eq!(max_left([(true, "abcdefghij", None)].into_iter(), 1), 9);
    }

    #[test]
    fn picker_max_left_tracks_icons_and_detail() {
        let picker = Picker::locations("Rows", vec![wide_row("abcdefghijkl", Some("  xy"))]);
        assert_eq!(picker_max_left(&picker, true, 10), 8);
        assert_eq!(picker_max_left(&picker, false, 10), 6);
        assert_eq!(symbol_picker_max_left(&picker, true, 10), 8);
        assert_eq!(symbol_picker_max_left(&picker, false, 10), 6);
    }

    #[test]
    fn sync_clamps_left_when_the_view_widens() {
        let mut app = init();
        app.picker = Some(PickerSession::test_files(
            PathBuf::new(),
            vec!["a".repeat(200)],
        ));
        let narrow = screen_viewport(60, 24);
        app.sync_active_picker_view(&narrow);
        let narrow_layout = app.active_picker_layout(&narrow).expect("narrow layout");
        let narrow_max = picker_max_left(
            app.picker.as_ref().expect("picker").picker(),
            app.icons,
            narrow_layout.results.width,
        );
        let picker = &mut app.picker.as_mut().expect("picker").picker;
        picker.scroll_view_horizontal(isize::MAX, false);
        assert_eq!(picker.view_left(), narrow_max);

        let wide = screen_viewport(120, 24);
        app.sync_active_picker_view(&wide);
        let wide_layout = app.active_picker_layout(&wide).expect("wide layout");
        let wide_max = picker_max_left(
            app.picker.as_ref().expect("picker").picker(),
            app.icons,
            wide_layout.results.width,
        );
        assert!(wide_max < narrow_max);
        assert_eq!(
            app.picker.as_ref().expect("picker").picker().view_left(),
            wide_max
        );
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
        app.sync_active_picker_view(&large);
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
        app.sync_active_picker_view(&small);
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
