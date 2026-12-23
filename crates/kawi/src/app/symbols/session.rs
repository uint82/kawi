use super::resolve::{identity, Identity};
use super::*;
use crate::app::lsp::LspUi;
use crate::app::picker::picker_row_at_offset;
use crate::app::preview::PreviewState;
use crate::mouse::DoubleClick;
use crossterm::event::KeyEvent;
use kawi_editor::Editor;
use kawi_lsp::SymbolEntry;
use kawi_picker::{Picker, PickerOutcome, PickerRow};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub(in crate::app) struct SymbolPreviewContext<'a> {
    pub(in crate::app) editor: &'a Editor,
    pub(in crate::app) lsp: &'a mut LspUi,
    pub(in crate::app) now: Instant,
}

pub(crate) struct SymbolSession {
    pub(super) picker: Picker,
    pub(super) root: PathBuf,
    pub(super) mode: SymbolMode,
    pub(super) entries: BTreeMap<u64, SymbolEntry>,
    pub(super) resolve_to_row: BTreeMap<u64, u64>,
    pub(super) next_id: u64,
    pub(super) document_request: Option<u64>,
    pub(super) workspace_request: Option<u64>,
    pub(super) workspace_deadline: Option<Instant>,
    pub(super) resolve_request: Option<u64>,
    pub(super) resolve_symbol: Option<u64>,
    pub(super) jump_after_resolve: bool,
    pub(super) preview: PreviewState,
    pub(super) double_click: DoubleClick<PickerRow>,
}

impl SymbolSession {
    pub(super) fn document(root: PathBuf, wake: Sender<()>) -> Self {
        let mut picker = Picker::symbols("Symbols", Vec::new());
        picker.set_loading(true);
        Self::new(picker, root, SymbolMode::Document, wake)
    }

    pub(super) fn workspace(root: PathBuf, wake: Sender<()>) -> Self {
        Self::new(
            Picker::workspace_symbols("Workspace symbols"),
            root,
            SymbolMode::Workspace,
            wake,
        )
    }

    fn new(picker: Picker, root: PathBuf, mode: SymbolMode, wake: Sender<()>) -> Self {
        let preview = PreviewState::new(root.clone(), wake);
        Self {
            picker,
            root,
            mode,
            entries: BTreeMap::new(),
            resolve_to_row: BTreeMap::new(),
            next_id: 0,
            document_request: None,
            workspace_request: None,
            workspace_deadline: None,
            resolve_request: None,
            resolve_symbol: None,
            jump_after_resolve: false,
            preview,
            double_click: DoubleClick::default(),
        }
    }

    pub(crate) fn picker(&self) -> &Picker {
        &self.picker
    }

    pub(in crate::app) fn set_view_height(&mut self, height: usize) {
        self.picker.set_view_height(height);
    }

    pub(in crate::app) fn set_view_width(&mut self, width: usize, max_left: usize) {
        self.picker.set_view_width(width, max_left);
    }

    pub(in crate::app) fn scroll_view_horizontal(&mut self, delta: isize, page: bool) {
        self.picker.scroll_view_horizontal(delta, page);
    }

    pub(in crate::app) fn set_preview_height(&mut self, height: usize) {
        self.preview.set_view_height(height);
    }

    pub(in crate::app) fn set_preview_width(&mut self, width: usize, tabstop: usize) {
        self.preview.set_view_width(width, tabstop);
    }

    pub(in crate::app) fn scroll_preview(&mut self, delta: isize, now: Instant) {
        self.preview.scroll_view(delta, now);
    }

    pub(in crate::app) fn scroll_preview_horizontal(&mut self, delta: isize, page: bool) {
        self.preview.scroll_horizontal(delta, page);
    }

    pub(in crate::app) fn click_row(
        &mut self,
        offset: usize,
        context: SymbolPreviewContext<'_>,
    ) -> Option<(PickerRow, bool)> {
        let SymbolPreviewContext { editor, lsp, now } = context;
        let row = picker_row_at_offset(&self.picker, offset)?;
        let selected = self.selected_id();
        self.picker.click_row(offset);
        let double = self.double_click.register(row.clone(), now);
        if self.selected_id() != selected {
            self.schedule_preview(editor, lsp, now);
        }
        Some((row, double))
    }

    pub(in crate::app) fn scroll_view(&mut self, delta: isize, context: SymbolPreviewContext<'_>) {
        let SymbolPreviewContext { editor, lsp, now } = context;
        let selected = self.selected_id();
        self.picker.scroll_view(delta);
        if self.selected_id() != selected {
            self.schedule_preview(editor, lsp, now);
        }
    }

    pub(super) fn set_document_request(&mut self, request: u64) {
        self.document_request = Some(request);
    }

    pub(super) fn handle_key(
        &mut self,
        key: KeyEvent,
        editor: &Editor,
        lsp: &mut LspUi,
        now: Instant,
    ) -> SymbolKeyOutcome {
        let selected = self.selected_id();
        match self.picker.handle_key(key) {
            PickerOutcome::Cancel => {
                self.close(lsp);
                return SymbolKeyOutcome::Closed;
            }
            PickerOutcome::Open(row) => {
                if let SymbolKeyOutcome::Jump(jump) = self.open_outcome(row, lsp) {
                    return SymbolKeyOutcome::Jump(jump);
                }
            }
            PickerOutcome::QueryChanged => self.query_changed(lsp, now),
            PickerOutcome::Consumed => {}
        }
        if self.selected_id() != selected {
            self.schedule_preview(editor, lsp, now);
        }
        SymbolKeyOutcome::Consumed
    }

    fn query_changed(&mut self, lsp: &mut LspUi, now: Instant) {
        if self.mode != SymbolMode::Workspace {
            return;
        }
        self.cancel_workspace_request(lsp);
        self.cancel_resolve(lsp);
        self.preview.clear();
        if self.picker.query().is_empty() {
            self.workspace_deadline = None;
            self.picker.set_workspace_symbols(Vec::new());
            return;
        }
        self.workspace_deadline = Some(now.checked_add(WORKSPACE_DEBOUNCE).unwrap_or(now));
        self.picker.set_loading(true);
    }

    pub(super) fn tick(&mut self, now: Instant, lsp: &mut LspUi) -> bool {
        let mut changed = false;
        if self
            .workspace_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.workspace_deadline = None;
            changed |= self.submit_workspace(lsp);
        }
        changed |= self.preview.tick(now);
        changed |= self.preview.poll(now);
        changed
    }

    fn submit_workspace(&mut self, lsp: &mut LspUi) -> bool {
        let query = self.picker.query().to_string();
        if query.is_empty() {
            return false;
        }
        match lsp.workspace_symbols(&query) {
            Ok(request) => {
                self.workspace_request = Some(request);
                self.picker.set_loading(true);
            }
            Err(message) => self.picker.set_status(Some(message.render())),
        }
        true
    }

    pub(super) fn wait_timeout(&self, now: Instant) -> Option<Duration> {
        [self.workspace_deadline, self.preview.deadline()]
            .into_iter()
            .flatten()
            .map(|deadline| deadline.saturating_duration_since(now))
            .min()
    }

    pub(crate) fn preview_state(&self) -> &PreviewState {
        &self.preview
    }

    pub(crate) fn detach(&mut self) {
        self.preview.detach();
    }

    pub(crate) fn paste(
        &mut self,
        text: &str,
        editor: &Editor,
        lsp: &mut LspUi,
    ) -> Result<(), String> {
        self.picker.insert_text(text);
        if self.mode == SymbolMode::Workspace {
            self.query_changed(lsp, Instant::now());
        } else {
            self.schedule_preview(editor, lsp, Instant::now());
        }
        Ok(())
    }

    pub(super) fn close(&mut self, lsp: &mut LspUi) {
        self.cancel_workspace_request(lsp);
        self.cancel_document_request(lsp);
        self.cancel_resolve(lsp);
        self.preview.clear();
    }

    fn cancel_workspace_request(&mut self, lsp: &mut LspUi) {
        if let Some(request) = self.workspace_request.take() {
            lsp.cancel_symbol_request(request);
        }
        self.workspace_deadline = None;
    }

    fn cancel_document_request(&mut self, lsp: &mut LspUi) {
        if let Some(request) = self.document_request.take() {
            lsp.cancel_symbol_request(request);
        }
    }

    pub(super) fn selected_row(&self) -> Option<&PickerRow> {
        let selected = self.picker.selected()?;
        self.picker.rows().get(selected)
    }

    fn selected_id(&self) -> Option<u64> {
        self.selected_row().and_then(|row| row.id)
    }

    pub(super) fn selected_identity(&self) -> Option<Identity> {
        let id = self.selected_row()?.id?;
        self.entries.get(&id).map(identity)
    }
}
