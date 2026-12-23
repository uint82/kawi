use super::*;
use crate::app::diagnostic::DiagnosticSource;
use crate::app::picker::mouse::{picker_mouse_action, PickerMouseAction};
use crate::app::App;
use crossterm::event::MouseEvent;
use kawi_editor::Editor;
use kawi_picker::PickerRow;
use std::path::PathBuf;
use std::time::Instant;

impl App {
    pub(in crate::app) fn open_document_symbols(&mut self) -> anyhow::Result<bool> {
        let Some(path) = path_absolute(&self.editor) else {
            self.show_error_code("E32", "No file name".to_string());
            return Ok(false);
        };
        self.lsp.sync_editor(&self.editor);
        if !self.lsp.supports_document_symbols() {
            self.show_source_failure(
                DiagnosticSource::LanguageServer,
                "No language server supports document symbols".to_string(),
            );
            return Ok(false);
        }
        let version = self.editor.buffer_revision();
        let cursor = (self.editor.row(), self.editor.col());
        let root = self.picker_root();
        let wake = self.events.wake();
        let cached = self.symbol_cache.get(&path, version).map(<[_]>::to_vec);
        let stale = cached
            .is_none()
            .then(|| self.symbol_cache.latest(&path).map(<[_]>::to_vec))
            .flatten();
        let mut session = SymbolSession::document(root, wake);
        if let Some(symbols) = cached {
            session.set_document_symbols(
                symbols,
                cursor,
                Instant::now(),
                &self.editor,
                &mut self.lsp,
            );
        } else {
            if let Some(symbols) = stale {
                session.set_document_symbols(
                    symbols,
                    cursor,
                    Instant::now(),
                    &self.editor,
                    &mut self.lsp,
                );
            }
            match self.lsp.document_symbols(&self.editor, version) {
                Ok(request) => session.set_document_request(request),
                Err(message) => {
                    self.show_diagnostic(message);
                    if session.picker().rows().is_empty() {
                        return Ok(false);
                    }
                }
            }
        }
        self.symbol_picker = Some(session);
        Ok(false)
    }

    pub(in crate::app) fn open_workspace_symbols(&mut self) -> anyhow::Result<bool> {
        if !self.lsp.supports_workspace_symbols() {
            self.show_source_failure(
                DiagnosticSource::LanguageServer,
                "No language server supports workspace symbols".to_string(),
            );
            return Ok(false);
        }
        self.symbol_picker = Some(SymbolSession::workspace(
            self.picker_root(),
            self.events.wake(),
        ));
        Ok(false)
    }

    pub(in crate::app) fn handle_symbol_picker_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> anyhow::Result<bool> {
        let Some(mut session) = self.symbol_picker.take() else {
            return Ok(false);
        };
        let now = Instant::now();
        let outcome = session.handle_key(key, &self.editor, &mut self.lsp, now);
        self.apply_symbol_outcome(session, outcome);
        Ok(false)
    }

    pub(in crate::app) fn handle_symbol_picker_mouse(
        &mut self,
        mouse: MouseEvent,
        results: kawi_tui::frame::Rect,
        preview: Option<kawi_tui::frame::Rect>,
    ) -> anyhow::Result<bool> {
        match picker_mouse_action(&mouse, results, preview) {
            Some(PickerMouseAction::Click(offset)) => {
                let context = SymbolPreviewContext {
                    editor: &self.editor,
                    lsp: &mut self.lsp,
                    now: Instant::now(),
                };
                let click = self
                    .symbol_picker
                    .as_mut()
                    .and_then(|session| session.click_row(offset, context));
                if let Some((row, true)) = click {
                    self.open_symbol_picker_row(row);
                }
            }
            Some(PickerMouseAction::ScrollResults(delta)) => {
                let context = SymbolPreviewContext {
                    editor: &self.editor,
                    lsp: &mut self.lsp,
                    now: Instant::now(),
                };
                if let Some(session) = self.symbol_picker.as_mut() {
                    session.scroll_view(delta, context);
                }
            }
            Some(PickerMouseAction::ScrollResultsHorizontal { delta, page }) => {
                if let Some(session) = self.symbol_picker.as_mut() {
                    session.scroll_view_horizontal(delta, page);
                }
            }
            Some(PickerMouseAction::ScrollPreview(delta)) => {
                if let Some(session) = self.symbol_picker.as_mut() {
                    session.scroll_preview(delta, Instant::now());
                }
            }
            Some(PickerMouseAction::ScrollPreviewHorizontal { delta, page }) => {
                if let Some(session) = self.symbol_picker.as_mut() {
                    session.scroll_preview_horizontal(delta, page);
                }
            }
            None => {}
        }
        Ok(false)
    }

    fn open_symbol_picker_row(&mut self, row: PickerRow) {
        let Some(mut session) = self.symbol_picker.take() else {
            return;
        };
        let outcome = session.open_outcome(row, &mut self.lsp);
        self.apply_symbol_outcome(session, outcome);
    }

    fn apply_symbol_outcome(&mut self, mut session: SymbolSession, outcome: SymbolKeyOutcome) {
        match outcome {
            SymbolKeyOutcome::Consumed => self.symbol_picker = Some(session),
            SymbolKeyOutcome::Closed => {}
            SymbolKeyOutcome::Jump(jump) => {
                session.close(&mut self.lsp);
                self.apply_symbol_jump(jump);
            }
        }
    }

    pub(in crate::app) fn poll_symbol_events(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        while let Some(event) = self.lsp.take_symbol_event() {
            changed = true;
            let jump = handle_event(
                event,
                &mut self.symbol_picker,
                &self.editor,
                &mut self.lsp,
                &mut self.symbol_cache,
                now,
            );
            if let Some(jump) = jump {
                if let Some(mut session) = self.symbol_picker.take() {
                    session.close(&mut self.lsp);
                }
                self.apply_symbol_jump(jump);
            }
        }
        changed
    }

    pub(in crate::app) fn symbols_tick(&mut self) -> bool {
        let now = Instant::now();
        self.symbol_picker
            .as_mut()
            .is_some_and(|session| session.tick(now, &mut self.lsp))
    }

    pub(in crate::app) fn symbols_wait_timeout(&self) -> Option<std::time::Duration> {
        self.symbol_picker
            .as_ref()
            .and_then(|session| session.wait_timeout(Instant::now()))
    }

    pub(in crate::app) fn symbol_picker_lines(&self) -> Vec<kawi_tui::frame::PickerLine<'_>> {
        let Some(session) = self.symbol_picker.as_ref() else {
            return Vec::new();
        };
        session
            .picker()
            .rows()
            .iter()
            .map(|row| kawi_tui::frame::PickerLine {
                icon: self.icons.then(|| kawi_tui::icons::for_path(&row.path)),
                primary: &row.display,
                detail: row.secondary.as_deref(),
                deprecated: row.deprecated,
            })
            .collect()
    }

    pub(in crate::app) fn symbol_preview(&self) -> Option<kawi_tui::frame::PickerPreview<'_>> {
        let session = self.symbol_picker.as_ref()?;
        crate::app::preview::preview_menu(
            session.preview_state(),
            self.editor.tabstop(),
            self.icons,
        )
    }

    fn apply_symbol_jump(&mut self, jump: SymbolJump) {
        self.editor.record_jump();
        if let Err(message) =
            self.open_file_location(&jump.path, Some(jump.line), Some(jump.column))
        {
            self.show_diagnostic(message);
            return;
        }
        self.reveal_cursor();
    }
}

fn path_absolute(editor: &Editor) -> Option<PathBuf> {
    if !editor.has_file() {
        return None;
    }
    let path = PathBuf::from(editor.filename());
    Some(std::path::absolute(&path).unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::test_support::temp_dir;
    use crate::Flavor;
    use crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use kawi_buffer::Buffer;
    use kawi_lsp::{CursorPosition, SymbolEntry, SymbolKind};

    fn symbol_entry(
        name: &str,
        path: &std::path::Path,
        selection: Option<(u32, u32)>,
    ) -> SymbolEntry {
        SymbolEntry {
            name: name.to_string(),
            detail: None,
            container: None,
            kind: SymbolKind::Function,
            deprecated: false,
            path: path.to_path_buf(),
            range: None,
            selection: selection.map(|(line, column)| CursorPosition { line, column }),
            server: None,
            resolve_id: None,
        }
    }

    fn symbols_app(root: &std::path::Path, symbols: Vec<SymbolEntry>) -> App {
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        app.set_screen_size(80, 24);
        let (wake, _) = std::sync::mpsc::channel();
        let mut session = SymbolSession::document(root.to_path_buf(), wake);
        session.set_document_symbols(symbols, (999, 0), Instant::now(), &app.editor, &mut app.lsp);
        app.symbol_picker = Some(session);
        app
    }

    fn symbol_mouse(kind: MouseEventKind, column: usize, row: usize) -> MouseEvent {
        MouseEvent {
            kind,
            column: column as u16,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn symbol_results(app: &App) -> kawi_tui::frame::Rect {
        let viewport = kawi_editor::Viewport::new(22, 80);
        app.active_picker_layout(&viewport).expect("layout").results
    }

    #[test]
    fn clicking_a_symbol_row_selects_it_and_schedules_preview() {
        let root = temp_dir("symbol_click");
        let path = root.join("main.rs");
        std::fs::write(&path, "one\ntwo\n").expect("write");
        let symbols = vec![
            symbol_entry("plain", &path, None),
            symbol_entry("located", &path, Some((1, 0))),
        ];
        let mut app = symbols_app(&root, symbols);
        assert!(app
            .symbol_picker
            .as_ref()
            .expect("symbol picker")
            .preview_state()
            .deadline()
            .is_none());
        let results = symbol_results(&app);
        app.handle_mouse(symbol_mouse(
            MouseEventKind::Down(MouseButton::Left),
            results.x + 1,
            results.y + 1,
        ))
        .expect("click");
        let session = app.symbol_picker.as_ref().expect("symbol picker");
        assert_eq!(session.picker().selected(), Some(1));
        assert!(session.preview_state().deadline().is_some());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn double_clicking_a_symbol_row_jumps_and_closes_the_picker() {
        let root = temp_dir("symbol_double_click");
        let path = root.join("main.rs");
        std::fs::write(&path, "one\ntwo\nthree\n").expect("write");
        let symbols = vec![symbol_entry("target", &path, Some((2, 1)))];
        let mut app = symbols_app(&root, symbols);
        let results = symbol_results(&app);
        let column = results.x + 1;
        let row = results.y;
        app.handle_mouse(symbol_mouse(
            MouseEventKind::Down(MouseButton::Left),
            column,
            row,
        ))
        .expect("first click");
        app.handle_mouse(symbol_mouse(
            MouseEventKind::Down(MouseButton::Left),
            column,
            row,
        ))
        .expect("second click");
        assert!(app.symbol_picker.is_none());
        assert_eq!((app.editor.row(), app.editor.col()), (2, 1));
        assert!(app.editor.has_file());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn double_clicking_a_symbol_without_a_location_keeps_the_picker_open() {
        let root = temp_dir("symbol_no_location");
        let path = root.join("main.rs");
        let symbols = vec![symbol_entry("plain", &path, None)];
        let mut app = symbols_app(&root, symbols);
        let results = symbol_results(&app);
        let column = results.x + 1;
        let row = results.y;
        app.handle_mouse(symbol_mouse(
            MouseEventKind::Down(MouseButton::Left),
            column,
            row,
        ))
        .expect("first click");
        app.handle_mouse(symbol_mouse(
            MouseEventKind::Down(MouseButton::Left),
            column,
            row,
        ))
        .expect("second click");
        let session = app.symbol_picker.as_ref().expect("symbol picker");
        assert_eq!(session.picker().status(), Some(NO_LOCATION));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn wheel_scrolling_symbols_schedules_preview_for_the_new_selection() {
        let root = temp_dir("symbol_wheel");
        let path = root.join("main.rs");
        std::fs::write(&path, "one\ntwo\n").expect("write");
        let symbols = (0..50)
            .map(|index| {
                let selection = (index != 0).then_some((1, 0));
                symbol_entry(&format!("symbol{index}"), &path, selection)
            })
            .collect();
        let mut app = symbols_app(&root, symbols);
        assert!(app
            .symbol_picker
            .as_ref()
            .expect("symbol picker")
            .preview_state()
            .deadline()
            .is_none());
        let results = symbol_results(&app);
        app.handle_mouse(symbol_mouse(
            MouseEventKind::ScrollDown,
            results.x + 1,
            results.y + 1,
        ))
        .expect("scroll");
        let session = app.symbol_picker.as_ref().expect("symbol picker");
        assert_eq!(session.picker().view_top(), 3);
        assert_eq!(session.picker().selected(), Some(3));
        assert!(session.preview_state().deadline().is_some());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn horizontal_wheel_scrolls_symbol_results_without_changing_selection() {
        let root = temp_dir("symbol_horizontal_wheel");
        let path = root.join("main.rs");
        std::fs::write(&path, "one\ntwo\n").expect("write");
        let symbols = vec![symbol_entry(&"a".repeat(200), &path, Some((1, 0)))];
        let mut app = symbols_app(&root, symbols);
        let deadline = app
            .symbol_picker
            .as_ref()
            .expect("symbol picker")
            .preview_state()
            .deadline();
        let results = symbol_results(&app);
        app.handle_mouse(symbol_mouse(
            MouseEventKind::ScrollRight,
            results.x + 1,
            results.y + 1,
        ))
        .expect("scroll");
        let session = app.symbol_picker.as_ref().expect("symbol picker");
        assert_eq!(
            session.picker().view_left(),
            crate::mouse::WHEEL_COLUMNS as usize
        );
        assert_eq!(session.picker().selected(), Some(0));
        assert_eq!(session.preview_state().deadline(), deadline);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn symbol_picker_layout_takes_precedence_over_the_main_picker() {
        let mut app = App::new(Buffer::from_string(""), Flavor::Vim);
        let (wake, _) = std::sync::mpsc::channel();
        app.picker = Some(crate::app::picker::PickerSession::test_files(
            PathBuf::new(),
            vec!["file.rs".to_string()],
        ));
        app.symbol_picker = Some(SymbolSession::workspace(PathBuf::new(), wake));
        let viewport = kawi_editor::Viewport::new(22, 80);
        let layout = app.active_picker_layout(&viewport).expect("layout");
        assert_eq!(
            layout.modal,
            crate::app::picker::layout::PickerModal::Symbol
        );
        assert!(layout.preview_enabled);
    }

    #[test]
    fn ctrl_o_returns_after_a_symbol_jump() {
        let root = std::env::temp_dir().join(format!("kawi_symbol_jump_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("project");
        let path = root.join("main.rs");
        std::fs::write(&path, "one\ntwo\nthree\n").expect("write");
        let mut app = App::new(
            Buffer::from_file(&path.to_string_lossy()).expect("buffer"),
            Flavor::Vim,
        );
        app.apply_symbol_jump(SymbolJump {
            path: path.clone(),
            line: 2,
            column: 1,
        });
        assert_eq!((app.editor.row(), app.editor.col()), (2, 1));
        app.handle_key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL))
            .expect("jump back");
        assert_eq!((app.editor.row(), app.editor.col()), (0, 0));
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}
