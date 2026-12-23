use super::*;
use crate::app::App;
use crate::keymap::Flavor;
use crate::mouse::{WHEEL_COLUMNS, WHEEL_LINES};
use crate::test_support::temp_dir;
use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
use kawi_buffer::Buffer;
use kawi_editor::Viewport;
use kawi_lsp::{CursorPosition, SymbolEntry, SymbolKind};
use kawi_tui::frame::Rect;
use std::path::Path;
use std::time::{Duration, Instant};

const TOTAL_LINES: usize = 100;
const SCREEN_WIDTH: u16 = 80;
const SCREEN_HEIGHT: u16 = 24;

fn symbol(name: &str, path: &Path, line: u32) -> SymbolEntry {
    SymbolEntry {
        name: name.to_string(),
        detail: None,
        container: None,
        kind: SymbolKind::Function,
        deprecated: false,
        path: path.to_path_buf(),
        range: None,
        selection: Some(CursorPosition { line, column: 0 }),
        server: None,
        resolve_id: None,
    }
}

fn write_lines(path: &Path, count: usize) {
    let text = (0..count)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(path, text).expect("write preview file");
}

fn write_wide_lines(path: &Path, count: usize, width: usize) {
    let line = "x".repeat(width);
    let text = std::iter::repeat_n(line, count)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(path, text).expect("write preview file");
}

fn symbols_app(root: &Path, symbols: Vec<SymbolEntry>) -> App {
    let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
    app.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let (wake, _) = std::sync::mpsc::channel();
    let mut session = SymbolSession::document(root.to_path_buf(), wake);
    session.set_document_symbols(symbols, (999, 0), Instant::now(), &app.editor, &mut app.lsp);
    app.symbol_picker = Some(session);
    app
}

fn viewport() -> Viewport {
    Viewport::new(
        usize::from(SCREEN_HEIGHT).saturating_sub(2).max(1),
        usize::from(SCREEN_WIDTH).max(1),
    )
}

fn preview_rect(app: &App) -> Rect {
    app.active_picker_layout(&viewport())
        .expect("layout")
        .preview
        .expect("preview")
}

fn wait_for_symbol_preview(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        app.symbols_tick();
        if app
            .symbol_picker
            .as_ref()
            .is_some_and(|session| !session.preview_state().lines().is_empty())
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("symbol preview did not load");
}

#[test]
fn wheel_over_symbol_preview_scrolls_without_changing_selection_or_schedule() {
    let root = temp_dir("symbol_preview_wheel");
    let path = root.join("main.rs");
    write_lines(&path, TOTAL_LINES);
    let symbols = vec![symbol("first", &path, 50), symbol("second", &path, 10)];
    let mut app = symbols_app(&root, symbols);
    wait_for_symbol_preview(&mut app);
    app.sync_active_picker_view(&viewport());
    let session = app.symbol_picker.as_ref().expect("symbol picker");
    let selected = session.picker().selected();
    let view_top = session.picker().view_top();
    let before = session.preview_state().top_line();
    let deadline = session.preview_state().deadline();
    assert_eq!(before, 45);
    assert_eq!(deadline, None);
    let preview = preview_rect(&app);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: (preview.x + 1) as u16,
        row: (preview.y + 1) as u16,
        modifiers: KeyModifiers::NONE,
    })
    .expect("scroll");
    let session = app.symbol_picker.as_ref().expect("symbol picker");
    assert_eq!(session.picker().selected(), selected);
    assert_eq!(session.picker().view_top(), view_top);
    assert_eq!(
        session.preview_state().top_line(),
        before + WHEEL_LINES.unsigned_abs()
    );
    assert_eq!(session.preview_state().deadline(), deadline);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn horizontal_wheel_over_symbol_preview_scrolls_without_changing_selection_or_schedule() {
    let root = temp_dir("symbol_preview_horizontal_wheel");
    let path = root.join("main.rs");
    write_wide_lines(&path, TOTAL_LINES, 200);
    let symbols = vec![symbol("first", &path, 50), symbol("second", &path, 10)];
    let mut app = symbols_app(&root, symbols);
    wait_for_symbol_preview(&mut app);
    app.sync_active_picker_view(&viewport());
    let session = app.symbol_picker.as_ref().expect("symbol picker");
    let selected = session.picker().selected();
    let view_top = session.picker().view_top();
    let before_top = session.preview_state().top_line();
    let deadline = session.preview_state().deadline();
    let preview = preview_rect(&app);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollRight,
        column: (preview.x + 1) as u16,
        row: (preview.y + 1) as u16,
        modifiers: KeyModifiers::NONE,
    })
    .expect("scroll");
    let session = app.symbol_picker.as_ref().expect("symbol picker");
    assert_eq!(session.picker().selected(), selected);
    assert_eq!(session.picker().view_top(), view_top);
    assert_eq!(session.preview_state().top_line(), before_top);
    assert_eq!(session.preview_state().left(), WHEEL_COLUMNS as usize);
    assert_eq!(session.preview_state().deadline(), deadline);
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollLeft,
        column: (preview.x + 1) as u16,
        row: (preview.y + 1) as u16,
        modifiers: KeyModifiers::NONE,
    })
    .expect("scroll back");
    let session = app.symbol_picker.as_ref().expect("symbol picker");
    assert_eq!(session.preview_state().left(), 0);
    std::fs::remove_dir_all(root).expect("cleanup");
}
