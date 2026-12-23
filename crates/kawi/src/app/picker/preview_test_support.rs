use crate::app::App;
use crate::app::PickerSession;
use crate::keymap::Flavor;
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use kawi_buffer::Buffer;
use kawi_editor::Viewport;
use kawi_picker::PickerRow;
use kawi_tui::frame::Rect;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) const SCREEN_WIDTH: u16 = 80;
pub(super) const SCREEN_HEIGHT: u16 = 24;
pub(super) const TOTAL_LINES: usize = 100;

pub(super) fn row(path: &str, line: usize) -> PickerRow {
    PickerRow {
        display: path.to_string(),
        path: path.to_string(),
        line: Some(line),
        column: None,
        buffer: None,
        secondary: None,
        deprecated: false,
        id: None,
    }
}

pub(super) fn write_lines(root: &Path, name: &str, count: usize) -> PathBuf {
    let path = root.join(name);
    let text = (0..count)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, text).expect("write preview file");
    path
}

pub(super) fn write_wide_lines(root: &Path, name: &str, count: usize, width: usize) -> PathBuf {
    let path = root.join(name);
    let line = "x".repeat(width);
    let text = std::iter::repeat_n(line, count)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, text).expect("write preview file");
    path
}

pub(super) fn preview_app(root: &Path, rows: Vec<PickerRow>) -> App {
    let mut app = App::new(Buffer::from_string("one\ntwo\n"), Flavor::Vim);
    app.picker = Some(PickerSession::locations(
        root.to_path_buf(),
        "Locations",
        rows,
    ));
    app.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    app
}

pub(super) fn viewport(width: u16) -> Viewport {
    Viewport::new(
        usize::from(SCREEN_HEIGHT).saturating_sub(2).max(1),
        usize::from(width).max(1),
    )
}

pub(super) fn sync_preview_height(app: &mut App) {
    app.sync_active_picker_view(&viewport(SCREEN_WIDTH));
}

pub(super) fn preview_rect(app: &App) -> Rect {
    app.active_picker_layout(&viewport(SCREEN_WIDTH))
        .expect("layout")
        .preview
        .expect("preview")
}

pub(super) fn preview_left(app: &App) -> usize {
    app.picker_preview.as_ref().expect("preview state").left()
}

pub(super) fn preview_top(app: &App) -> usize {
    app.picker_preview
        .as_ref()
        .expect("preview state")
        .top_line()
}

pub(super) fn wait_for_preview(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        app.picker_preview_tick();
        if app
            .picker_preview
            .as_ref()
            .is_some_and(|preview| !preview.lines().is_empty())
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("preview did not load");
}

pub(super) fn wait_for_preview_refill(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        app.picker_preview_tick();
        if app
            .picker_preview
            .as_ref()
            .is_some_and(|preview| preview.first_line() > 0)
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("preview did not refill");
}

pub(super) fn mouse_event(kind: MouseEventKind, rect: Rect) -> MouseEvent {
    MouseEvent {
        kind,
        column: (rect.x + 1) as u16,
        row: (rect.y + 1) as u16,
        modifiers: KeyModifiers::NONE,
    }
}

pub(super) fn scroll_at(app: &mut App, kind: MouseEventKind, rect: Rect) {
    app.handle_mouse(mouse_event(kind, rect)).expect("scroll");
}

pub(super) fn click_at(app: &mut App, rect: Rect) {
    scroll_at(app, MouseEventKind::Down(MouseButton::Left), rect);
}

pub(super) fn selected(app: &App) -> Option<usize> {
    app.picker.as_ref().expect("picker").picker().selected()
}

pub(super) fn result_view_top(app: &App) -> usize {
    app.picker.as_ref().expect("picker").picker().view_top()
}

pub(super) fn result_view_left(app: &App) -> usize {
    app.picker.as_ref().expect("picker").picker().view_left()
}

pub(super) fn cursor(app: &App) -> (usize, usize) {
    (app.editor.row(), app.editor.col())
}
