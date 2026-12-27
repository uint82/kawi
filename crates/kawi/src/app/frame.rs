use std::io::Stdout;

use anyhow::Result;
use kawi_editor::Mode;
use kawi_picker::{Picker, PickerKind, PickerRow};
use kawi_tui::{
    frame::{
        CompletionMenu, DebugPanel, Frame, PaneFrame, PickerLine, PickerMenu, TaskPanel,
        TerminalPanel,
    },
    icons::{self, Icon},
    render,
    statusbar::StatusInfo,
    CursorStyle, Selection,
};

use super::{picker::layout::PickerModal, rename, replace_stage, App};

fn cursor_style_for(mode: Mode) -> CursorStyle {
    match mode {
        Mode::Insert => CursorStyle::Bar,
        Mode::Replace => CursorStyle::Underline,
        _ => CursorStyle::Block,
    }
}

impl App {
    pub(crate) fn draw_frame(
        &mut self,
        out: &mut Stdout,
        renderer: &mut render::Renderer,
    ) -> Result<()> {
        self.sync_plugin_memory();
        self.plugin_decorations.rebase(&self.editor);
        self.refresh_bracket_match();
        self.prepare_completion_overlay();
        self.sync_explorer_marks();
        if let Some(rect) = self.debug_panel_rect() {
            self.debug
                .sync_panel_selection(rect.height.saturating_sub(1));
        }
        let viewport = kawi_editor::Viewport::new(
            self.screen_height.saturating_sub(2).max(1),
            self.screen_width.max(1),
        );
        self.sync_active_picker_view(&viewport);
        let overlay_data = self.overlay_data();
        let overlay = overlay_data.as_ref().map(|data| data.view());
        let layout = self.window_layout();
        let explorer_view = self.explorer_view();
        let explorer = explorer_view
            .as_ref()
            .map(|view| kawi_tui::frame::ExplorerPanel {
                rect: view.rect,
                title: view.title,
                status: &view.status,
                focused: view.focused,
                rows: &view.rows,
                selected: view.selected,
                offset: view.offset,
                error: view.error,
            });
        let data = self.frame_panes(&layout);
        let git = self.git_status.display();
        let plugin_segments = self.plugin_statusline.segments();
        let statuses: Vec<StatusInfo> = data
            .iter()
            .map(|pane| StatusInfo {
                filename: &pane.filename,
                icon: self.icons.then(|| icons::for_path(&pane.filename)),
                dirty: pane.dirty,
                readonly: pane.readonly,
                row: pane.row,
                col: pane.col,
                virtcol: pane.virtcol,
                line_empty: pane.line_empty,
                empty_buffer: pane.empty_buffer,
                mode: pane.mode,
                mode_kind: pane.mode_kind,
                lsp: pane.lsp.as_deref(),
                debug: if pane.active {
                    self.debug.display()
                } else {
                    None
                },
                diagnostics: &pane.diagnostics,
                workspace_diagnostics: pane
                    .workspace_diagnostics
                    .as_ref()
                    .map(|value| value.text.as_str()),
                workspace_diagnostics_severity: pane
                    .workspace_diagnostics
                    .as_ref()
                    .map(|value| value.severity),
                external: pane.external,
                git,
                filetype: pane.filetype,
                file_size: pane.file_size,
                indent: pane.indent.as_deref(),
                encoding: pane.encoding,
                eol: pane.eol,
                selection: pane.selection_status.as_deref(),
                macro_recording: pane.macro_recording,
                percent: pane.percent.as_deref(),
                plugins: &plugin_segments,
            })
            .collect();
        let explorer_focused = self.explorer.is_focused();
        let debug_focused = self.debug_focus;
        let diagnostic_underline = self.diagnostic_options.underline;
        let panes: Vec<PaneFrame<'_>> = data
            .iter()
            .zip(statuses.iter())
            .map(|(pane, status)| PaneFrame {
                rect: pane.rect,
                active: pane.active && !explorer_focused && !debug_focused,
                lines: &pane.lines,
                rows: &pane.rows,
                gutter: &pane.gutter,
                signs: pane.signs.as_deref(),
                diagnostic_line_severities: &pane.diagnostic_line_severities,
                fold_column_width: pane.fold_column_width,
                diagnostic_spans: &pane.diagnostic_spans,
                diagnostic_underline,
                decorations: &pane.decorations,
                virtual_texts: &pane.virtual_texts,
                plugin_virtual_texts: &pane.plugin_virtual_texts,
                left_width: pane.left_width,
                search_spans: &pane.search_spans,
                preview_spans: &pane.preview_spans,
                syntax_spans: pane.syntax_spans.as_ref(),
                rulers: &pane.rulers,
                selection: pane.selection,
                bracket_match: pane.bracket_match,
                viewport: pane.viewport,
                cursor_col: pane.cursor_col,
                cursor_screen_row: pane.cursor_screen_row,
                row: pane.row,
                tabstop: pane.tabstop,
                eob_fill: pane.eob_fill,
                status,
            })
            .collect();
        let search_status = self.editor.search_status_text();
        let symbol_items = self.symbol_picker_lines();
        let symbol_preview = self.symbol_preview();
        let picker_preview = self.picker_preview_menu();
        let icons = self.icons;
        let picker_items: Vec<kawi_tui::frame::PickerLine<'_>> = self
            .picker
            .as_ref()
            .map(|session| {
                let kind = session.picker().kind();
                session
                    .picker()
                    .rows()
                    .iter()
                    .map(|row| kawi_tui::frame::PickerLine {
                        icon: picker_row_icon(kind, row, icons),
                        primary: &row.display,
                        detail: row.secondary.as_deref(),
                        deprecated: row.deprecated,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let settings_picker = self
            .plugin_settings
            .as_ref()
            .and_then(|settings| settings.picker());
        let settings_picker_items = settings_picker
            .map(|picker| picker_lines(picker, icons))
            .unwrap_or_default();
        let settings_picker_menu =
            settings_picker.map(|state| picker_menu(state, &settings_picker_items, false, None));
        let plugin_picker = (!self.has_native_dialog_active())
            .then(|| self.plugin_ui.picker())
            .flatten();
        let plugin_picker_items = plugin_picker
            .map(|picker| picker_lines(picker, icons))
            .unwrap_or_default();
        let plugin_picker_menu =
            plugin_picker.map(|state| picker_menu(state, &plugin_picker_items, false, None));
        let git_lines = self.git_status.view_lines();
        let git_icons = self.git_status.view_icons();
        let git_picker_lines: Vec<kawi_tui::frame::PickerLine<'_>> = git_lines
            .iter()
            .enumerate()
            .map(|(index, line)| kawi_tui::frame::PickerLine {
                icon: if icons {
                    git_icons.get(index).copied().flatten()
                } else {
                    None
                },
                primary: line,
                detail: None,
                deprecated: false,
            })
            .collect();
        let active_picker = self.active_picker_layout(&viewport);
        let picker = settings_picker_menu
            .or_else(|| {
                let layout = active_picker.filter(|layout| layout.modal == PickerModal::Symbol)?;
                self.symbol_picker.as_ref().map(|session| {
                    let state = session.picker();
                    kawi_tui::frame::PickerMenu {
                        title: state.title(),
                        query: state.query(),
                        cursor: state.cursor(),
                        items: &symbol_items,
                        selected: state.selected(),
                        top: Some(state.view_top()),
                        left: Some(state.view_left()),
                        loading: state.loading(),
                        status: state.status(),
                        replace_hint: false,
                        file_hint: false,
                        preview_enabled: layout.preview_enabled,
                        preview: symbol_preview,
                    }
                })
            })
            .or_else(|| {
                let layout = active_picker.filter(|layout| layout.modal == PickerModal::Main)?;
                self.picker.as_ref().map(|session| {
                    let state = session.picker();
                    kawi_tui::frame::PickerMenu {
                        title: state.title(),
                        query: state.query(),
                        cursor: state.cursor(),
                        items: &picker_items,
                        selected: state.selected(),
                        top: Some(state.view_top()),
                        left: Some(state.view_left()),
                        loading: state.loading(),
                        status: state.status(),
                        replace_hint: state.kind() == PickerKind::Grep,
                        file_hint: state.kind() == PickerKind::Files,
                        preview_enabled: layout.preview_enabled,
                        preview: picker_preview,
                    }
                })
            })
            .or_else(|| {
                self.git_status
                    .has_view()
                    .then(|| kawi_tui::frame::PickerMenu {
                        title: "Git status",
                        query: "",
                        cursor: 0,
                        items: &git_picker_lines,
                        selected: self.git_status.view_selected(),
                        top: None,
                        left: None,
                        loading: false,
                        status: self.git_status.view_status(),
                        replace_hint: false,
                        file_hint: false,
                        preview_enabled: false,
                        preview: None,
                    })
            })
            .or(plugin_picker_menu);
        let replace_state = self.replace.as_ref();
        let replace_rows: Vec<String> = replace_state
            .map(|session| session.rows().to_vec())
            .unwrap_or_default();
        let replace_icons: Vec<Option<Icon>> = if self.icons {
            replace_state
                .map(|session| session.icons().to_vec())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let replace = replace_state.map(|session| kawi_tui::frame::ReplaceMenu {
            stage: replace_stage(session.stage()),
            query: session.query(),
            replacement: session.replacement(),
            cursor: session.cursor(),
            items: &replace_rows,
            icons: &replace_icons,
            selected: session.selected(),
            loading: session.loading(),
            status: session.status(),
            matches: session.matches(),
            files: session.files(),
        });
        let plugin_panels = if self.pager.is_none() {
            self.plugin_panel_views()
        } else {
            Vec::new()
        };
        let debug_rows = self.debug_panel_rows();
        let debug = self.debug_panel_rect().map(|rect| DebugPanel {
            rect,
            title: "Debug",
            status: self.debug.panel_status(),
            focused: self.debug_focus,
            rows: &debug_rows,
            selected: Some(self.debug.panel_selected()),
            offset: self.debug.panel_offset(),
        });
        let task_lines = self
            .task_panel_rect()
            .map(|rect| self.task_panel_lines(rect.height.saturating_sub(1)))
            .unwrap_or_default();
        let task_title = self.task_panel_title();
        let task = self.task_panel_rect().map(|rect| TaskPanel {
            rect,
            title: task_title.as_deref().unwrap_or("Task"),
            status: self.task_panel_status().unwrap_or_default(),
            lines: &task_lines,
        });
        let terminal_lines = if self.pager.is_some() {
            Vec::new()
        } else {
            self.terminal_panel_rect()
                .map(|rect| {
                    self.terminal
                        .lines(rect.width, rect.height.saturating_sub(1))
                })
                .unwrap_or_default()
        };
        let terminal_title = self.terminal.title();
        let terminal_status = self.terminal.status();
        let terminal = if self.pager.is_some() {
            None
        } else {
            self.terminal_panel_rect().map(|rect| TerminalPanel {
                rect,
                title: terminal_title,
                status: terminal_status,
                lines: &terminal_lines,
                cursor: self.terminal.cursor(),
                focused: self.terminal_focus,
            })
        };
        let plugin_progress = self.plugin_ui.progress_text();
        let message = if self.plugin_settings.is_some() {
            self.message.as_deref().or(plugin_progress.as_deref())
        } else {
            plugin_progress.as_deref().or(self.message.as_deref())
        };
        let frame = Frame {
            panes: &panes,
            separators: &layout.separators,
            pager: self.pager.as_deref(),
            completion: self.completion_menu(),
            overlay,
            picker,
            replace,
            explorer,
            debug,
            plugin_panels: &plugin_panels,
            task,
            terminal,
            viewport: &viewport,
            message,
            message_severity: self.message_severity,
            prompt: self
                .plugin_settings
                .as_ref()
                .and_then(|settings| settings.prompt())
                .or_else(|| {
                    self.file_ops_prompt()
                        .or_else(|| self.rename.as_ref().and_then(rename::RenameSession::prompt))
                        .or_else(|| {
                            self.branch_prompt
                                .as_ref()
                                .and_then(super::git_branch::BranchPrompt::prompt)
                        })
                })
                .or_else(|| {
                    (!self.has_native_dialog_active())
                        .then(|| self.plugin_ui.prompt())
                        .flatten()
                }),
            command: self.editor.command_prompt(),
            search: self.editor.search_prompt(),
            search_delimiter: self.editor.search_prompt_delimiter(),
            search_status: search_status.as_deref(),
            showcmd: self.showcmd_text(),
            cursor_style: cursor_style_for(self.editor.mode()),
            theme: &self.theme,
            statusline: &self.statusline,
        };
        renderer.draw(out, &frame)
    }

    fn completion_menu(&self) -> Option<CompletionMenu<'_>> {
        self.plugin_prompt_items()
            .map(|(items, selected)| CompletionMenu {
                items,
                selected: Some(selected),
            })
            .or_else(|| {
                self.conflict.as_ref().map(|session| CompletionMenu {
                    items: session.items(),
                    selected: session.selected(),
                })
            })
            .or_else(|| {
                self.code_actions.as_ref().map(|session| CompletionMenu {
                    items: session.items(),
                    selected: session.selected(),
                })
            })
            .or_else(|| {
                self.message_prompt.as_ref().map(|session| CompletionMenu {
                    items: session.items(),
                    selected: session.selected(),
                })
            })
            .or_else(|| {
                self.snippet_choices.as_ref().map(|session| CompletionMenu {
                    items: session.items(),
                    selected: session.selected(),
                })
            })
            .or_else(|| {
                self.editor
                    .completion_view()
                    .map(|(items, selected)| CompletionMenu { items, selected })
            })
    }

    pub(crate) fn frame_selection(&self) -> Option<Selection> {
        if self.editor.mode() == Mode::VisualBlock {
            let (top, left, bottom, right, ragged) = self.editor.block_bounds()?;
            return Some(Selection::Block {
                top,
                left,
                bottom,
                right,
                ragged,
            });
        }
        self.editor
            .selection_range()
            .map(|(start, end)| Selection::Range { start, end })
    }
}

fn picker_lines(picker: &Picker, icons: bool) -> Vec<PickerLine<'_>> {
    picker
        .rows()
        .iter()
        .map(|row| PickerLine {
            icon: picker_row_icon(picker.kind(), row, icons),
            primary: &row.display,
            detail: row.secondary.as_deref(),
            deprecated: row.deprecated,
        })
        .collect()
}

pub(in crate::app) fn picker_row_icon(
    kind: PickerKind,
    row: &PickerRow,
    enabled: bool,
) -> Option<Icon> {
    if !enabled {
        return None;
    }
    match kind {
        PickerKind::GitBranches => Some(icons::BRANCH),
        PickerKind::GitLog => Some(icons::COMMIT),
        _ if row.path.is_empty() => None,
        _ => Some(icons::for_path(&row.path)),
    }
}

fn picker_menu<'a>(
    state: &'a Picker,
    items: &'a [PickerLine<'a>],
    preview_enabled: bool,
    preview: Option<kawi_tui::frame::PickerPreview<'a>>,
) -> PickerMenu<'a> {
    PickerMenu {
        title: state.title(),
        query: state.query(),
        cursor: state.cursor(),
        items,
        selected: state.selected(),
        top: None,
        left: None,
        loading: state.loading(),
        status: state.status(),
        replace_hint: false,
        file_hint: false,
        preview_enabled,
        preview,
    }
}
