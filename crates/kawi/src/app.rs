use crate::file_views::FileViewStore;
use anyhow::{anyhow, Result};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use diagnostic::{Diagnostic, DiagnosticSource};
use kawi_buffer::Buffer;
use ropey::Rope;
use std::collections::{BTreeMap, BTreeSet};
use std::io::stdout;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod apply_journal;
mod autosave;
mod code_action;
mod codes;
mod color_preview;
mod command_completion;
mod command_execute;
mod command_text;
mod completion;
mod config;
mod conflict;
mod debug;
mod delayed;
mod diagnostic;
mod diagnostic_deferral;
mod diagnostic_index;
mod diagnostic_popup;
pub(crate) mod diagnostic_ui;
mod directory;
mod disk;
mod editor_sync;
mod explorer;
mod file_ops;
mod focus;
#[cfg(test)]
mod focus_tests;
mod formatter;
mod formatter_service;
mod formatting;
mod frame;
#[cfg(test)]
mod frame_tests;
mod git;
mod git_branch;
mod git_commit;
mod git_load;
mod git_status;
mod health;
mod help;
mod hover;
mod identity;
mod key_binding;
mod keyguide;
mod language;
mod lsp;
mod lsp_colors;
mod lsp_diagnostics;
mod lsp_lifecycle;
mod lsp_menu;
mod lsp_navigation;
mod lsp_status;
mod lsp_text;
mod macro_codec;
mod macro_ops;
mod map_command;
mod merge_conflict;
mod messages;
#[cfg(test)]
mod messages_tests;
mod open_url;
mod options;
mod overlay;
mod overlay_scroll;
mod path_match;
mod picker;
mod plugin;
mod position_remap;
mod preview;
mod problems;
mod project;
mod quickfix;
mod recovery;
mod rename;
mod replace;
mod replace_apply;
mod restore;
mod retarget;
mod save;
mod save_all;
mod show_message;
mod signature;
mod signcolumn;
mod snippet;
mod status;
mod symbols;
mod syntax_first_paint;
mod syntax_prewarm;
mod synthetic_input;
mod task;
mod terminal_ui;
mod text_input;
mod undo;
mod undo_commands;
#[cfg(test)]
mod undo_test_support;
mod undo_tree;
mod views;
mod window;
mod workspace_edit;

const FRAME_INTERVAL: Duration = Duration::from_millis(16);

struct KeyPluginWait {
    plugins: BTreeSet<String>,
    deadline: Instant,
}

#[derive(Clone, Copy)]
enum MarkOperator {
    Delete,
    Change,
    Yank,
}

enum Redraw {
    Quit,
    Redraw,
}

struct SyntaxCache {
    spans: Vec<SyntaxSpan>,
    text: Rope,
    text_revision: u64,
    window: std::ops::Range<usize>,
    key: SyntaxKey,
    generation: u64,
}

use crate::command::{CommandHandler, CommandRegistry};
use crate::event::EventQueue;
use crate::keymap::{
    ActiveKeymap, Flavor, KeyChord, KeyContext, KeySequence, Keymap, KeymapResolver, ResolveOutcome,
};
use crate::mouse::{horizontal_wheel_delta, horizontal_wheel_page, wheel_delta};
use crate::options::SignColumnMode;
use crate::state::{self, StatePaths};
use focus::FocusTarget;
use git::{GitSession, GitStage};
use kawi_editor::{
    Action, Command, Editor, GitCommand, MatchSpan, PickerCommand, QuickfixCommand, SearchOutcome,
    TaskCommand, WindowOptions, FALLBACK_HEIGHT, FALLBACK_WIDTH,
};
use kawi_picker::PickerKind;
use kawi_syntax::{shift_spans, SyntaxKey, SyntaxRequest, SyntaxResult, SyntaxService, SyntaxSpan};
use kawi_task::Tasks;
use kawi_tui::{
    frame::{MessageSeverity, SearchSpan},
    terminal,
    theme::Theme,
};
use lsp::LspUi;
use picker::PickerSession;
use problems::Problems;
use replace::{is_replace_key, ReplaceOutcome, ReplaceSession, ReplaceStage};
use task::TaskSession;
use window::{FocusDirection, Windows};

pub struct App {
    editor: Editor,
    keymap: ActiveKeymap,
    commands: CommandRegistry,
    keymaps: KeymapResolver,
    plugins: plugin::PluginRuntime,
    plugin_manager: crate::plugin_manager::PluginManager,
    plugin_prompt: Option<crate::plugin_manager::PluginPrompt>,
    plugin_ui: plugin::PluginUi,
    plugin_panel: plugin::PluginPanels,
    plugin_overlays: plugin::PluginOverlays,
    plugin_decorations: plugin::PluginDecorations,
    plugin_styles: plugin::PluginStyles,
    plugin_statusline: plugin::PluginStatusline,
    plugin_settings: Option<plugin::PluginSettingsUi>,
    keymaps_path: Option<PathBuf>,
    leaders: Vec<KeyChord>,
    send_keys_depth: usize,
    synthetic_input_depth: usize,
    flavor: Flavor,
    theme: Theme,
    theme_dir: Option<PathBuf>,
    message: Option<String>,
    message_severity: MessageSeverity,
    message_history: messages::MessageHistory,
    pager: Option<Vec<String>>,
    macros: macro_ops::MacroEngine,
    synthetic: synthetic_input::SyntheticInput,
    last_command: Option<String>,
    syntax: Option<SyntaxService>,
    syntax_spans: Vec<SyntaxSpan>,
    syntax_text: Rope,
    syntax_text_revision: u64,
    syntax_window: std::ops::Range<usize>,
    syntax_key: Option<SyntaxKey>,
    syntax_spans_key: Option<SyntaxKey>,
    syntax_pending: bool,
    syntax_latest: u64,
    syntax_applied: u64,
    window_syntax: BTreeMap<window::WindowId, SyntaxCache>,
    picker: Option<PickerSession>,
    picker_preview: Option<preview::PreviewState>,
    picker_preview_key: Option<preview::PreviewKey>,
    symbol_picker: Option<symbols::SymbolSession>,
    symbol_cache: symbols::SymbolCache,
    replace: Option<ReplaceSession>,
    rename: Option<rename::RenameSession>,
    file_ops: Option<file_ops::FileOpSession>,
    pending_file_op: Option<file_ops::PendingFileOp>,
    branch_prompt: Option<git_branch::BranchPrompt>,
    completion: Option<completion::CompletionSession>,
    snippet: Option<snippet::SnippetSession>,
    snippet_choices: Option<snippet::SnippetChoiceSession>,
    completion_auto: completion::AutoTrigger,
    completion_options: completion::CompletionOptions,
    overlay_options: overlay::options::OverlayOptions,
    diagnostic_options: diagnostic_ui::DiagnosticOptions,
    color_preview: bool,
    icons: bool,
    signature: Option<signature::SignatureSession>,
    signature_auto: signature::SignatureAuto,
    signature_open: char,
    hover: Option<hover::HoverSession>,
    diagnostic_popup: Option<diagnostic_popup::DiagnosticPopup>,
    help: Option<help::HelpSession>,
    code_actions: Option<code_action::CodeActionSession>,
    message_prompt: Option<show_message::ShowMessageSession>,
    git: Option<GitSession>,
    git_path: Option<PathBuf>,
    git_load: Option<kawi_git::FileLoadService>,
    git_load_generation: u64,
    git_loading: bool,
    git_status_path: Option<PathBuf>,
    git_error: Option<String>,
    git_signs: bool,
    signcolumn: SignColumnMode,
    eob_fill: char,
    git_status: git_status::GitStatusState,
    git_commit: git_commit::GitCommitState,
    git_branch: git_branch::GitBranchState,
    ipc: Option<crate::ipc::Server>,
    ipc_root: Option<PathBuf>,
    lsp: LspUi,
    debug: debug::DebugUi,
    tasks: Tasks,
    task: TaskSession,
    terminal: terminal_ui::TerminalUi,
    terminal_focus: bool,
    terminal_focus_key: Option<key_binding::KeyBinding>,
    debug_focus: bool,
    explorer: explorer::ExplorerState,
    directory: directory::DirectoryBuffers,
    directory_loading: directory::DirectoryLoading,
    directory_options: directory::DirectoryOptions,
    disk: disk::DiskState,
    file_watch: Option<kawi_watch::WatchService>,
    file_views: Option<FileViewStore>,
    loaded_views: BTreeSet<(String, String)>,
    conflict: Option<conflict::ConflictSession>,
    merge_conflict: merge_conflict::MergeConflictState,
    formatter_service: Option<formatter_service::FormatterService>,
    pending_format: Option<formatting::PendingFormat>,
    pending_save: Option<save::PendingSave>,
    pending_save_all: Option<directory::PendingSaveAll>,
    save_batch_id: u64,
    format_on_save: bool,
    quit_pending: bool,
    autosave: autosave::Autosave,
    problems: Problems,
    problem_pane_dirty: bool,
    problem_pane_deadline: Option<std::time::Instant>,
    windows: Windows,
    screen_width: usize,
    screen_height: usize,
    window_prefix: bool,
    events: EventQueue,
    key_input: bool,
    key_plugin_wait: Option<KeyPluginWait>,
    recovery: Option<crate::recovery::RecoveryManager>,
    recovery_prompt: Option<recovery::RecoveryPrompt>,
    apply_recovery: Option<directory::PendingRecovery>,
    pending_startup_recovery: Option<recovery::PendingRecoveryStart>,
    pending_session_buffers: Vec<restore::PendingBufferLoad>,
    session_restore: Option<restore::PendingSessionRestore>,
    undo: undo::UndoState,
    window_defaults: WindowOptions,
    editor_sync: editor_sync::EditorSync,
    last_frame: Instant,
    keyguide_enabled: bool,
    keyguide_delay: Duration,
    keyguide_since: Option<Instant>,
    keyguide_visible: bool,
    keyguide_cache: Option<keyguide::KeyGuideCache>,
    status_spinner: usize,
    statusline: kawi_tui::statusbar::StatusBarConfig,
}

impl App {
    pub fn new(buffer: Buffer, flavor: Flavor) -> Self {
        let _ = kawi_git::git_version();
        let mut editor = Editor::new(buffer);
        editor.set_clipboard(Box::new(kawi_tui::clipboard::SystemClipboard::new()));
        let windows = Windows::new(editor.buffer_number(), editor.view_state());
        let commands = CommandRegistry::new();
        let keymaps = KeymapResolver::new(&commands);
        let mut app = Self {
            editor,
            keymap: ActiveKeymap::for_flavor(flavor),
            commands,
            keymaps,
            plugins: plugin::PluginRuntime::default(),
            plugin_manager: crate::plugin_manager::PluginManager::default(),
            plugin_prompt: None,
            plugin_ui: plugin::PluginUi::default(),
            plugin_panel: plugin::PluginPanels::default(),
            plugin_overlays: plugin::PluginOverlays::default(),
            plugin_decorations: plugin::PluginDecorations::default(),
            plugin_styles: plugin::PluginStyles::default(),
            plugin_statusline: plugin::PluginStatusline::default(),
            plugin_settings: None,
            keymaps_path: None,
            leaders: crate::keymap::default_leaders(),
            send_keys_depth: 0,
            synthetic_input_depth: 0,
            flavor,
            theme: Theme::default(),
            theme_dir: None,
            message: None,
            message_severity: MessageSeverity::default(),
            message_history: messages::MessageHistory::new(),
            pager: None,
            macros: macro_ops::MacroEngine::new(),
            synthetic: synthetic_input::SyntheticInput::default(),
            last_command: None,
            syntax: None,
            syntax_spans: Vec::new(),
            syntax_text: Rope::new(),
            syntax_text_revision: 0,
            syntax_window: 0..0,
            syntax_key: None,
            syntax_spans_key: None,
            syntax_pending: false,
            syntax_latest: 0,
            syntax_applied: 0,
            window_syntax: BTreeMap::new(),
            picker: None,
            picker_preview: None,
            picker_preview_key: None,
            symbol_picker: None,
            symbol_cache: symbols::SymbolCache::default(),
            replace: None,
            rename: None,
            file_ops: None,
            pending_file_op: None,
            branch_prompt: None,
            completion: None,
            snippet: None,
            snippet_choices: None,
            completion_auto: completion::AutoTrigger::new(),
            completion_options: completion::CompletionOptions::default(),
            overlay_options: overlay::options::OverlayOptions::default(),
            diagnostic_options: diagnostic_ui::DiagnosticOptions::default(),
            color_preview: true,
            icons: true,
            signature: None,
            signature_auto: signature::SignatureAuto::new(),
            signature_open: signature::DEFAULT_OPEN,
            hover: None,
            diagnostic_popup: None,
            help: None,
            code_actions: None,
            message_prompt: None,
            git: None,
            git_path: None,
            git_load: None,
            git_load_generation: 0,
            git_loading: false,
            git_status_path: None,
            git_error: None,
            git_signs: false,
            signcolumn: SignColumnMode::default(),
            eob_fill: options::DEFAULT_EOB_FILL,
            git_status: git_status::GitStatusState::default(),
            git_commit: git_commit::GitCommitState::default(),
            git_branch: git_branch::GitBranchState::default(),
            ipc: None,
            ipc_root: None,
            lsp: LspUi::default(),
            debug: debug::DebugUi::default(),
            tasks: Tasks::default(),
            task: TaskSession::default(),
            terminal: terminal_ui::TerminalUi::default(),
            terminal_focus: false,
            terminal_focus_key: Some(key_binding::KeyBinding::control('g')),
            debug_focus: false,
            explorer: explorer::ExplorerState::default(),
            directory: directory::DirectoryBuffers::default(),
            directory_loading: directory::DirectoryLoading::default(),
            directory_options: directory::DirectoryOptions::default(),
            disk: disk::DiskState::default(),
            file_watch: None,
            file_views: None,
            loaded_views: BTreeSet::new(),
            conflict: None,
            merge_conflict: merge_conflict::MergeConflictState::default(),
            formatter_service: None,
            pending_format: None,
            pending_save: None,
            pending_save_all: None,
            save_batch_id: 0,
            format_on_save: false,
            quit_pending: false,
            autosave: autosave::Autosave::default(),
            problems: Problems::default(),
            problem_pane_dirty: false,
            problem_pane_deadline: None,
            windows,
            screen_width: FALLBACK_WIDTH,
            screen_height: FALLBACK_HEIGHT.saturating_add(2),
            window_prefix: false,
            events: EventQueue::new(),
            key_input: false,
            key_plugin_wait: None,
            recovery: None,
            recovery_prompt: None,
            apply_recovery: None,
            pending_startup_recovery: None,
            pending_session_buffers: Vec::new(),
            session_restore: None,
            undo: undo::UndoState::default(),
            window_defaults: WindowOptions::default(),
            editor_sync: editor_sync::EditorSync::default(),
            last_frame: Instant::now(),
            keyguide_enabled: true,
            keyguide_delay: Duration::from_millis(crate::options::KEYGUIDE_DELAY_DEFAULT as u64),
            keyguide_since: None,
            keyguide_visible: false,
            keyguide_cache: None,
            status_spinner: 0,
            statusline: kawi_tui::statusbar::StatusBarConfig::default(),
        };
        app.explorer.set_wake(app.events.wake());
        app.directory_loading.set_wake(app.events.wake());
        app.directory.set_wake(app.events.wake());
        app.refresh_command_completion();
        app.rebuild_plugin_styles();
        app.sync_merge_conflicts();
        app
    }

    pub fn run(&mut self) -> Result<()> {
        crate::recovery::install_panic_hook();
        self.sync_viewport_size();
        self.start_syntax_prewarm();
        self.events.start_input_thread()?;
        self.events.start_signal_handlers()?;
        self.start_file_watch();
        self.ensure_ipc();
        self.refresh_git_status();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run_loop()));
        self.lsp.detach_servers();
        self.git_status.shutdown_detached();
        self.terminal_focus = false;
        self.debug_focus = false;
        self.terminal.close_for_exit();
        self.detach_background_services();
        self.plugins.shutdown();
        self.abort_git_editor_on_exit();
        self.persist_clean_undos();
        match outcome {
            Ok(result) => {
                if result.is_err() || self.events.shutdown_requested() {
                    self.finish_recovery_abnormal();
                } else {
                    self.finish_recovery_normal();
                }
                result
            }
            Err(payload) => {
                self.finish_recovery_abnormal();
                std::panic::resume_unwind(payload);
            }
        }
    }

    fn detach_background_services(&mut self) {
        if let Some(watch) = self.file_watch.as_mut() {
            watch.detach();
        }
        self.explorer.detach_watch();
        self.directory.detach_watch();
        if let Some(preview) = self.picker_preview.as_mut() {
            preview.detach();
        }
        if let Some(session) = self.symbol_picker.as_mut() {
            session.detach();
        }
        if let Some(syntax) = self.syntax.as_mut() {
            syntax.detach();
        }
        if let Some(ipc) = self.ipc.as_mut() {
            ipc.detach();
        }
    }

    pub fn save_state(&self) {
        let Some(paths) = StatePaths::resolve() else {
            return;
        };
        let _ = state::save(&self.editor, &paths);
    }

    pub(crate) fn show_startup_warning(&mut self, warning: String) {
        let warning = match self.message.take() {
            Some(existing) if !existing.is_empty() => format!("{existing}\n{warning}"),
            _ => warning,
        };
        self.show_warning(warning);
    }

    #[cfg(test)]
    pub fn editor_mode(&self) -> kawi_editor::Mode {
        self.editor.mode()
    }

    #[cfg(test)]
    pub fn editor_selection(&self) -> Option<((usize, usize), (usize, usize))> {
        self.editor.selection_range()
    }

    #[cfg(test)]
    pub fn cursor_position(&self) -> (usize, usize) {
        (self.editor.row(), self.editor.col())
    }

    #[cfg(test)]
    pub fn viewport_top(&self) -> usize {
        self.editor.view_top()
    }

    #[cfg(test)]
    pub fn last_message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    #[cfg(test)]
    pub fn last_message_severity(&self) -> MessageSeverity {
        self.message_severity
    }

    #[cfg(test)]
    pub fn pager_lines(&self) -> Option<&[String]> {
        self.pager.as_deref()
    }

    #[cfg(test)]
    pub fn search_status_line(&self) -> Option<String> {
        self.editor.search_status_text()
    }

    #[cfg(test)]
    pub fn theme_name(&self) -> &str {
        &self.theme.name
    }

    fn run_loop(&mut self) -> Result<()> {
        let mut out = stdout();
        let mut renderer = kawi_tui::render::Renderer::new();
        loop {
            self.flush_deferred_editor_sync(Instant::now());
            self.sync_active_window();
            self.sync_undo_histories();
            self.show_recovery_prompt_if_ready();
            self.sync_git_deferred();
            self.sync_merge_conflicts_deferred();
            self.poll_git_load();
            self.poll_formatter();
            self.sync_ipc();
            self.sync_git_status();
            self.poll_git_status();
            self.poll_explorer();
            self.poll_directory_loads();
            self.sync_lsp();
            self.poll_symbol_events();
            self.symbols_tick();
            self.sync_task();
            self.plugins.sync_tasks();
            self.sync_terminal();
            self.sync_watched_files();
            self.sync_directory_watch();
            self.maybe_open_conflict();
            self.save_tick();
            self.autosave_tick();
            if self.quit_pending {
                return Ok(());
            }
            if self.picker.is_none() && self.replace.is_none() {
                self.refresh_syntax();
            }
            self.problem_pane_tick();
            self.refresh_picker();
            self.refresh_replace();
            self.picker_preview_tick();
            self.draw_frame(&mut out, &mut renderer)?;
            self.last_frame = Instant::now();
            let recovery_started = self.start_pending_recovery();
            let session_started = self.start_pending_session_restore();
            if recovery_started || session_started {
                continue;
            }
            if matches!(self.wait_for_redraw()?, Redraw::Quit) {
                return Ok(());
            }
        }
    }

    fn wait_for_redraw(&mut self) -> Result<Redraw> {
        let mut input_seen = false;
        let mut redraw = false;
        loop {
            if self.events.shutdown_requested() {
                return Ok(Redraw::Quit);
            }
            let advance = self.advance_synthetic_input()?;
            redraw |= advance.progressed;
            if advance.quit {
                return Ok(Redraw::Quit);
            }
            if self.drain_buffered_input(&mut redraw, &mut input_seen)? {
                return Ok(Redraw::Quit);
            }
            let events = self.events.take_input();
            if !events.is_empty() {
                input_seen = true;
            }
            for event in events {
                if self.synthetic.is_active() {
                    let advance = self.advance_synthetic_input()?;
                    redraw |= advance.progressed;
                    if advance.quit {
                        return Ok(Redraw::Quit);
                    }
                }
                if self.apply_event(event, &mut redraw)? {
                    return Ok(Redraw::Quit);
                }
                if !self.synthetic.is_active()
                    && self.drain_buffered_input(&mut redraw, &mut input_seen)?
                {
                    return Ok(Redraw::Quit);
                }
            }
            redraw |= self.sync_keyguide();
            if let Some(quit) = self.flush_mapping_timeout()? {
                if quit {
                    return Ok(Redraw::Quit);
                }
                redraw = true;
            }
            redraw |= self.lsp.sync_editor(&self.editor);
            redraw |= self.lsp.poll_events(&self.editor);
            redraw |= self.sync_debug()?;
            redraw |= self.poll_symbol_events();
            redraw |= self.symbols_tick();
            redraw |= self.completion_tick();
            redraw |= self.signature_tick();
            redraw |= self.poll_file_watch();
            self.sync_watched_files();
            redraw |= self.poll_directory_watch();
            self.sync_directory_watch();
            self.maybe_open_conflict();
            self.update_signcolumn_width();
            redraw |= self.lsp.update_display();
            redraw |= self.sync_ipc();
            redraw |= self.sync_git_status();
            redraw |= self.poll_git_status();
            redraw |= self.poll_git_load();
            redraw |= self.poll_formatter();
            redraw |= self.poll_explorer();
            redraw |= self.poll_directory_loads();
            redraw |= self.poll_session_restore();
            redraw |= self.poll_plugins();
            redraw |= self.wait_for_key_plugin_command()?;
            let advance = self.advance_synthetic_input()?;
            redraw |= advance.progressed;
            if advance.quit {
                return Ok(Redraw::Quit);
            }
            if self.drain_buffered_input(&mut redraw, &mut input_seen)? {
                return Ok(Redraw::Quit);
            }
            redraw |= self.sync_task();
            self.plugins.sync_tasks();
            redraw |= self.sync_terminal();
            redraw |= self.problem_pane_tick();
            redraw |= self.save_tick();
            redraw |= self.autosave_tick();
            if self.quit_pending {
                return Ok(Redraw::Quit);
            }
            if self.picker.is_some() || self.replace.is_some() {
                redraw |= self.refresh_picker() | self.refresh_replace();
            } else {
                redraw |= self.apply_syntax_results();
            }
            redraw |= self.picker_preview_tick();
            redraw |= self.recovery_tick();
            if redraw {
                if !input_seen {
                    redraw |= self.wait_for_frame_budget()?;
                    if self.synthetic.can_advance() {
                        continue;
                    }
                }
                return Ok(Redraw::Redraw);
            }
            if self.events.input_closed() {
                return Err(anyhow!("terminal input closed"));
            }
            let timeout = shortest_timeout(
                shortest_timeout(self.recovery_wait_timeout(), self.save_wait_timeout()),
                shortest_timeout(
                    self.autosave_wait_timeout(),
                    self.problem_pane_wait_timeout(),
                ),
            );
            let timeout = shortest_timeout(timeout, self.completion_wait_timeout());
            let timeout = shortest_timeout(timeout, self.signature_wait_timeout());
            let timeout = shortest_timeout(timeout, self.symbols_wait_timeout());
            let timeout = shortest_timeout(timeout, self.lsp.color_wait_timeout());
            let timeout = shortest_timeout(timeout, self.picker_preview_wait_timeout());
            let spinner_timeout = self.status_spinner_timeout();
            let timeout = shortest_timeout(timeout, spinner_timeout);
            let timeout = shortest_timeout(timeout, self.keyguide_wait_timeout());
            let timeout = shortest_timeout(timeout, self.mapping_wait_timeout());
            let timeout = shortest_timeout(timeout, self.plugin_wait_timeout());
            let editor_timeout = self.deferred_editor_sync_timeout(Instant::now());
            let timeout = shortest_timeout(timeout, editor_timeout);
            match timeout {
                Some(timeout) => {
                    let started = Instant::now();
                    self.events.wait_timeout(timeout)?;
                    let waited = started.elapsed();
                    if spinner_timeout.is_some_and(|spinner| spinner <= waited) {
                        self.advance_status_spinner();
                        return Ok(Redraw::Redraw);
                    }
                    if editor_timeout.is_some_and(|editor| editor <= waited) {
                        return Ok(Redraw::Redraw);
                    }
                }
                None => self.events.wait()?,
            }
        }
    }

    fn plugin_wait_timeout(&self) -> Option<Duration> {
        let now = Instant::now();
        match (
            self.plugins.pending_deadline(now),
            self.plugins.timer_deadline(now),
        ) {
            (Some(pending), Some(timer)) => Some(pending.min(timer)),
            (pending, timer) => pending.or(timer),
        }
    }

    fn wait_for_frame_budget(&mut self) -> Result<bool> {
        let mut redraw = false;
        loop {
            if self.synthetic.can_advance() {
                return Ok(redraw);
            }
            let elapsed = self.last_frame.elapsed();
            if elapsed >= FRAME_INTERVAL {
                return Ok(redraw);
            }
            self.events.wait_timeout(FRAME_INTERVAL - elapsed)?;
            redraw |= self.poll_plugins();
        }
    }

    // Returns true after painting a new document synchronously.
    fn refresh_syntax(&mut self) -> bool {
        let Some(key) = self.editor.syntax_key() else {
            self.clear_syntax_spans();
            self.syntax_key = None;
            self.syntax_pending = false;
            self.apply_syntax_results();
            return false;
        };
        let same_request = self.syntax_key.is_some_and(|submitted| {
            submitted.document == key.document
                && submitted.revision == key.revision
                && submitted.language == key.language
                && submitted.top == key.top
                && submitted.end == key.end
        });
        let covered = self.syntax_spans_cover(&key);
        if (self.syntax_pending && same_request) || covered {
            self.apply_syntax_results();
            return false;
        }
        let document_changed = self.syntax_spans_key.is_none_or(|applied| {
            applied.document != key.document || applied.language != key.language
        });
        if document_changed {
            self.clear_syntax_spans();
        }
        let base_revision = self
            .syntax_key
            .filter(|submitted| {
                submitted.document == key.document && submitted.language == key.language
            })
            .map(|submitted| submitted.revision)
            .or_else(|| {
                self.syntax_spans_key
                    .filter(|applied| {
                        applied.document == key.document && applied.language == key.language
                    })
                    .map(|_| self.syntax_text_revision)
            })
            .unwrap_or(key.revision);
        if let Some(request) = self.editor.syntax_request_since(base_revision) {
            if document_changed {
                self.paint_syntax_first(request);
                return true;
            }
            self.shift_syntax_spans(&request);
            self.queue_syntax_request(request);
            return false;
        }
        self.syntax_pending = false;
        self.apply_syntax_results();
        false
    }

    fn queue_syntax_request(&mut self, request: SyntaxRequest) {
        let key = request.key;
        self.syntax_text = request.text.clone();
        self.syntax_text_revision = key.revision;
        let wake = self.events.wake();
        let service = self
            .syntax
            .get_or_insert_with(|| SyntaxService::with_wake(wake));
        self.syntax_latest = service.submit(request);
        self.syntax_pending = true;
        self.syntax_key = Some(key);
    }

    fn shift_syntax_spans(&mut self, request: &SyntaxRequest) {
        let Some(applied) = self.syntax_spans_key else {
            return;
        };
        if applied.document != request.key.document || applied.language != request.key.language {
            return;
        }
        if request.edits.is_empty() {
            if self.syntax_text_revision != request.key.revision {
                self.clear_syntax_spans();
            }
            return;
        }
        self.syntax_spans = shift_spans(
            &self.syntax_spans,
            &self.syntax_text,
            &request.text,
            &request.edits,
        );
        self.syntax_text = request.text.clone();
        self.syntax_text_revision = request.key.revision;
    }

    fn syntax_spans_cover(&self, key: &SyntaxKey) -> bool {
        self.syntax_spans_key.is_some_and(|applied| {
            applied.document == key.document
                && applied.revision == key.revision
                && applied.language == key.language
                && self.syntax_window.start <= key.top
                && key.end <= self.syntax_window.end
        })
    }

    fn clear_syntax_spans(&mut self) {
        self.syntax_spans.clear();
        self.syntax_text = Rope::new();
        self.syntax_text_revision = 0;
        self.syntax_window = 0..0;
        self.syntax_spans_key = None;
    }

    fn apply_syntax_results(&mut self) -> bool {
        let mut results = Vec::new();
        if let Some(service) = self.syntax.as_ref() {
            while let Some(result) = service.try_recv() {
                results.push(result);
            }
        }
        let mut changed = false;
        for result in results {
            changed |= self.apply_syntax_result(result);
        }
        changed
    }

    fn apply_syntax_result(&mut self, result: SyntaxResult) -> bool {
        let latest = result.generation == self.syntax_latest;
        let mut changed = latest;
        if latest {
            self.syntax_pending = false;
        }
        let Some(current) = self.editor.syntax_key() else {
            return changed;
        };
        if result.key.document == current.document
            && result.key.revision == current.revision
            && result.key.language == current.language
            && result.generation >= self.syntax_applied
            && result.window.start <= current.top
            && current.end <= result.window.end
        {
            self.syntax_spans = result.spans;
            self.syntax_text_revision = result.key.revision;
            self.syntax_window = result.window;
            self.syntax_spans_key = Some(result.key);
            self.syntax_applied = result.generation;
            changed = true;
        }
        changed
    }

    fn showcmd_text(&self) -> Option<String> {
        let pending = if self.window_prefix {
            Some("^W".to_string())
        } else {
            self.keymaps
                .pending_text()
                .or_else(|| self.keymap.pending_text().map(str::to_string))
        };
        match (self.macros.recording_register(), pending.as_deref()) {
            (Some(register), Some(pending)) => Some(format!("recording @{register} {pending}")),
            (Some(register), None) => Some(format!("recording @{register}")),
            (None, pending) => pending.map(str::to_string),
        }
    }

    #[cfg(test)]
    fn status_snapshot(&self) -> kawi_tui::statusbar::StatusInfo<'_> {
        kawi_tui::statusbar::StatusInfo {
            filename: self.editor.filename(),
            icon: self
                .icons
                .then(|| kawi_tui::icons::for_path(self.editor.filename())),
            dirty: self.editor.is_dirty(),
            readonly: self.editor.current_buffer_is_readonly(),
            row: self.editor.row(),
            col: self.editor.col(),
            virtcol: self.editor.virtcol(),
            line_empty: !self.editor.mode().is_insert() && self.editor.cursor_line_empty(),
            empty_buffer: self.editor.is_empty(),
            mode: self.keymap.mode_label(self.editor.mode()),
            mode_kind: self.editor.mode().into(),
            lsp: self.lsp.status(),
            debug: self.debug.display(),
            diagnostics: &[],
            workspace_diagnostics: None,
            workspace_diagnostics_severity: None,
            external: self.disk_status(self.editor.buffer_number()),
            git: self.git_status.display(),
            filetype: None,
            file_size: None,
            indent: None,
            encoding: None,
            eol: None,
            selection: None,
            macro_recording: None,
            percent: None,
            plugins: &[],
        }
    }

    fn sync_lsp(&mut self) {
        self.lsp.set_color_preview(self.color_preview);
        let path = self.problem_path();
        let number = self.editor.buffer_number();
        let edits = path
            .as_deref()
            .and_then(|path| self.problems.editor_revision(path))
            .and_then(|base| self.editor.buffer_text_edits_since(number, base));
        self.problems.observe_editor(
            path.as_deref(),
            self.editor.buffer_revision(),
            self.editor.document_snapshot(),
            edits,
        );
        if self.editor.current_buffer_is_readonly() {
            self.lsp.detach();
        } else {
            self.lsp.refresh(&self.editor);
        }
        self.apply_diagnostic_updates();
        self.update_signcolumn_width();
        if let Some(diagnostic) = self.lsp.take_message() {
            self.show_diagnostic(diagnostic);
        }
        if let Some(result) = self.lsp.take_location() {
            self.handle_location_result(result);
        }
        if let Some(hover) = self.lsp.take_hover() {
            self.handle_hover_result(hover);
        }
        if let Some(event) = self.lsp.take_completion() {
            self.handle_completion_event(event);
        }
        if let Some(event) = self.lsp.take_completion_resolved() {
            self.handle_completion_resolved(event);
        }
        if let Some(request) = self.lsp.take_completion_resolve_failed() {
            self.handle_completion_resolve_failed(request);
        }
        if self
            .signature
            .as_ref()
            .is_some_and(|session| session.buffer() != self.editor.buffer_number())
        {
            self.hide_signature();
        }
        if self.lsp.take_signature_failed().is_some() {
            self.hide_signature();
        }
        if let Some(event) = self.lsp.take_signature() {
            self.signature = Some(signature::SignatureSession::new(
                event,
                self.editor.language_id(),
                self.signature_open,
                self.editor.buffer_number(),
            ));
        }
        if let Some(event) = self.lsp.take_code_actions() {
            self.handle_code_action_event(event);
        }
        // Taken only into a free slot. A queued request that jumped the
        // gun would put its text on the message row over the prompt the
        // user is actually looking at.
        if self.message_prompt.is_none() {
            self.activate_next_show_message();
        }
        self.handle_formatting_result();
        self.sync_rename();
        self.handle_file_operation_result();
    }

    fn update(&mut self, event: Event) -> Result<bool> {
        if self.synthetic.is_active() {
            match &event {
                Event::Key(key) if synthetic_input::is_interrupt_key(*key) => {
                    self.stop_synthetic_input();
                    return Ok(false);
                }
                Event::Key(_) | Event::Paste(_) | Event::Mouse(_) => {
                    self.synthetic.buffer_event(event);
                    return Ok(false);
                }
                _ => {}
            }
        }
        let result = match event {
            Event::Key(key) => self.handle_key(key),
            Event::Resize(cols, rows) => self.handle_resize(cols, rows),
            Event::Mouse(mouse) => self.handle_mouse(mouse),
            Event::Paste(text) => self.handle_paste(text),
            Event::FocusLost => {
                self.autosave_focus_lost();
                self.hide_signature();
                Ok(false)
            }
            Event::FocusGained => {
                self.sync_watched_files();
                self.refresh_git_status();
                Ok(false)
            }
        };
        self.sync_language_settings();
        self.sync_file_view();
        self.sync_active_window();
        result
    }

    fn apply_event(&mut self, event: Event, redraw: &mut bool) -> Result<bool> {
        let needs_redraw = self.input_event_needs_redraw(&event);
        if self.update(event)? {
            return Ok(true);
        }
        *redraw |= needs_redraw;
        let advance = self.advance_synthetic_input()?;
        *redraw |= advance.progressed;
        Ok(advance.quit)
    }

    fn drain_buffered_input(&mut self, redraw: &mut bool, input_seen: &mut bool) -> Result<bool> {
        while !self.synthetic.is_active() {
            let Some(event) = self.synthetic.take_buffered_event() else {
                break;
            };
            *input_seen = true;
            if self.apply_event(event, redraw)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn input_event_needs_redraw(&self, event: &Event) -> bool {
        if !self.synthetic.is_active() {
            return self.input_needs_redraw(event);
        }
        match event {
            Event::Key(key) if synthetic_input::is_interrupt_key(*key) => true,
            Event::Key(_) | Event::Paste(_) | Event::Mouse(_) => false,
            _ => self.input_needs_redraw(event),
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Result<bool> {
        if self.is_plugin_prompt_active() || self.plugin_settings.is_some() {
            return self.handle_noop();
        }
        let native_dialog = self.has_native_dialog_active();
        if !native_dialog {
            if let Some((plugin, id)) = self.plugin_ui.focused_overlay() {
                if matches!(mouse.kind, MouseEventKind::Down(_))
                    && !self
                        .plugin_overlay_rect_for(&plugin, id)
                        .contains(mouse.column as usize, mouse.row as usize)
                {
                    self.close_plugin_overlay_id(id, kawi_plugin::OverlayCloseReason::FocusLost);
                }
                return self.handle_noop();
            }
        }
        self.window_prefix = false;
        if !native_dialog {
            if let Some(result) = self.handle_plugin_panel_mouse(mouse) {
                return Ok(result);
            }
        }
        if self.plugin_panel.is_focused() {
            self.unfocus_plugin_panel();
        }
        if let Some(result) = self.handle_terminal_mouse(mouse) {
            return Ok(result);
        }
        if matches!(
            mouse.kind,
            MouseEventKind::Down(MouseButton::Left)
                | MouseEventKind::ScrollUp
                | MouseEventKind::ScrollDown
        ) {
            self.terminal_focus = false;
            self.debug_focus = false;
        }
        if self.close_diagnostic_popup() {
            return self.handle_noop();
        }
        if self.hover.is_some() {
            self.hover = None;
            return self.handle_noop();
        }
        if self.picker.is_some() || self.symbol_picker.is_some() {
            self.dismiss_lsp_menu();
            return self.handle_picker_mouse(mouse);
        }
        if self.replace.is_some()
            || self.rename.is_some()
            || self.file_ops.is_some()
            || self.pending_file_op.is_some()
            || self.completion.is_some()
            || self.snippet_choices.is_some()
            || self.code_actions.is_some()
            || self.message_prompt.is_some()
            || self.signature.is_some()
            || self.conflict.is_some()
        {
            self.dismiss_lsp_menu();
            return self.handle_noop();
        }
        if self.pager.is_some() {
            return self.handle_noop();
        }
        if self.explorer_contains_mouse(&mouse) {
            return self.handle_explorer_mouse(mouse);
        }
        if self.explorer.is_focused() {
            self.explorer.focus_editor();
        }
        let column = usize::from(mouse.column);
        let screen_row = usize::from(mouse.row);
        let Some((id, rect)) = self.pane_at(column, screen_row) else {
            return self.handle_noop();
        };
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if !self.focus_mouse_pane(id) {
                    return self.handle_noop();
                }
                if screen_row >= rect.y.saturating_add(rect.height.saturating_sub(1)) {
                    return self.handle_noop();
                }
                let (row, col) = self.mouse_position(rect, column, screen_row);
                self.jump_to(row, col)
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if id != self.windows.active()
                    || screen_row >= rect.y.saturating_add(rect.height.saturating_sub(1))
                {
                    return self.handle_noop();
                }
                let (row, col) = self.mouse_position(rect, column, screen_row);
                self.drag_to(row, col)
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                if !self.focus_mouse_pane(id) {
                    return self.handle_noop();
                }
                match wheel_delta(&mouse) {
                    Some(delta) => self.scroll_by(delta),
                    None => self.handle_noop(),
                }
            }
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                if !self.focus_mouse_pane(id) {
                    return self.handle_noop();
                }
                let page = horizontal_wheel_page(&mouse);
                match horizontal_wheel_delta(&mouse) {
                    Some(delta) => self.scroll_horizontally(delta, page),
                    None => self.handle_noop(),
                }
            }
            _ => self.handle_noop(),
        }
    }

    fn focus_mouse_pane(&mut self, id: window::WindowId) -> bool {
        if id == self.windows.active() {
            return true;
        }
        self.focus_window(id)
    }

    fn mouse_position(
        &self,
        rect: kawi_tui::frame::Rect,
        column: usize,
        screen_row: usize,
    ) -> (usize, usize) {
        let local_row = screen_row
            .saturating_sub(rect.y)
            .min(rect.height.saturating_sub(2));
        let row = self
            .editor
            .buffer_row_at_screen_clamped(local_row)
            .unwrap_or_else(|| self.editor.view_top());
        let screen_col = column.saturating_sub(rect.x);
        let col = self.editor.buffer_col_at_screen(row, screen_col);
        (row, col)
    }

    fn jump_to(&mut self, row: usize, col: usize) -> Result<bool> {
        self.exit_visual_if_active();
        self.editor.apply(Action::JumpTo(row, col));
        self.reveal_cursor();
        Ok(false)
    }

    fn exit_visual_if_active(&mut self) {
        if self.editor.mode().is_visual() {
            self.editor.apply(Action::ExitVisual);
        }
    }

    fn drag_to(&mut self, row: usize, col: usize) -> Result<bool> {
        self.ensure_visual();
        self.editor.apply(Action::JumpTo(row, col));
        self.reveal_cursor();
        Ok(false)
    }

    fn scroll_by(&mut self, delta: isize) -> Result<bool> {
        self.editor.scroll_wheel(delta);
        Ok(false)
    }

    fn scroll_horizontally(&mut self, delta: isize, page: bool) -> Result<bool> {
        self.editor.scroll_wheel_horizontal(delta, page);
        Ok(false)
    }

    fn ensure_visual(&mut self) {
        if !self.editor.mode().is_visual() {
            self.editor.apply(Action::EnterVisual);
        }
    }

    fn handle_resize(&mut self, cols: u16, rows: u16) -> Result<bool> {
        self.set_viewport_size(cols, rows);
        self.sync_terminal_panel_size();
        self.reveal_cursor();
        Ok(false)
    }

    fn set_viewport_size(&mut self, cols: u16, rows: u16) {
        self.set_screen_size(cols, rows);
    }

    fn sync_viewport_size(&mut self) {
        if let Ok((cols, rows)) = terminal::size() {
            self.set_viewport_size(cols, rows);
        }
    }

    fn reveal_cursor(&mut self) {
        self.editor.reveal_cursor();
        self.editor.reveal_cursor_horizontally();
    }

    pub(crate) fn cancel_pending_input(&mut self) {
        self.window_prefix = false;
        self.keymap.reset_pending();
        self.keymaps.clear_pending();
        self.editor.apply(Action::CancelPending);
    }

    pub(crate) fn has_native_dialog_active(&self) -> bool {
        self.is_plugin_prompt_active()
            || self.plugin_settings.is_some()
            || self.apply_recovery_prompt_visible()
            || self.recovery_prompt_visible()
            || self.pager.is_some()
            || self.replace.is_some()
            || self.picker.is_some()
            || self.symbol_picker.is_some()
            || self.git_status.has_view()
            || self.completion.is_some()
            || self.snippet_choices.is_some()
            || self.code_actions.is_some()
            || self.message_prompt.is_some()
            || self.diagnostic_popup.is_some()
            || self.conflict.is_some()
            || self.rename.is_some()
            || self.file_ops.is_some()
            || self.pending_file_op.is_some()
            || self.branch_prompt.is_some()
            || self.directory.has_pending()
            || self.git_commit.has_pending_push()
            || self.merge_conflict.has_pending_abort()
            || self.has_pending_branch_action()
            || self.signature.is_some()
            || self.editor.command_prompt().is_some()
            || self.editor.search_prompt().is_some()
    }

    pub(crate) fn is_transient_overlay_active(&self) -> bool {
        self.pager.is_some()
            || self.replace.is_some()
            || self.picker.is_some()
            || self.symbol_picker.is_some()
            || self.git_status.has_view()
            || self.completion.is_some()
            || self.snippet_choices.is_some()
            || self.code_actions.is_some()
            || self.message_prompt.is_some()
            || self.diagnostic_popup.is_some()
            || self.hover.is_some()
            || self.conflict.is_some()
            || self.rename.is_some()
            || self.file_ops.is_some()
            || self.pending_file_op.is_some()
            || self.branch_prompt.is_some()
            || self.directory.has_pending()
            || self.git_commit.has_pending_push()
            || self.merge_conflict.has_pending_abort()
            || self.has_pending_branch_action()
            || self.signature.is_some()
            || self.plugin_overlays.has_overlay()
    }

    fn handle_key(&mut self, key: KeyEvent) -> Result<bool> {
        let previous = self.key_input;
        self.key_input = true;
        let result = self.handle_key_inner(key);
        self.key_input = previous;
        let result = self.finish_key_dispatch(result);
        self.sync_current_directory();
        self.sync_active_window();
        self.sync_keyguide();
        result
    }

    fn finish_key_dispatch(&mut self, result: Result<bool>) -> Result<bool> {
        match result {
            Ok(true) => {
                self.stop_synthetic_input();
                Ok(true)
            }
            Err(error) => {
                self.stop_synthetic_input();
                Err(error)
            }
            Ok(false) => {
                let advance = self.advance_synthetic_input()?;
                Ok(advance.quit)
            }
        }
    }

    fn input_needs_redraw(&self, event: &Event) -> bool {
        event_needs_redraw(event)
            && !matches!(event, Event::Key(key) if self.key_waits_for_overlay(key))
    }

    fn take_overlay_command_key(&mut self, key: KeyEvent) -> bool {
        if let Some((_, id)) = self.plugin_ui.focused_overlay() {
            if key.code == KeyCode::Char(':') {
                self.close_plugin_overlay_id(id, kawi_plugin::OverlayCloseReason::Command);
                return true;
            }
            let _ = self.handle_plugin_overlay_key(id, key);
        } else {
            self.handle_plugin_ui_key(key);
        }
        false
    }

    fn handle_key_inner(&mut self, key: KeyEvent) -> Result<bool> {
        if self.is_plugin_prompt_active() {
            if self.synthetic_input_depth == 0 {
                self.handle_plugin_prompt_key(key);
            }
            return Ok(false);
        }
        if self.plugin_settings.is_some() {
            if self.synthetic_input_depth == 0 {
                self.handle_plugin_settings_key(key);
            }
            return Ok(false);
        }
        if !self.has_native_dialog_active() && self.plugin_ui.has_foreground() {
            let closed_for_command =
                self.synthetic_input_depth == 0 && self.take_overlay_command_key(key);
            if !closed_for_command {
                return Ok(false);
            }
        }
        if self.apply_recovery_prompt_visible() {
            return Ok(self.handle_apply_recovery_prompt_key(key));
        }
        if self.recovery_prompt_visible() {
            return self.handle_recovery_prompt_key(key);
        }
        if let Some(result) = self.handle_terminal_focus_key(key)? {
            return Ok(result);
        }
        if self.window_prefix {
            self.window_prefix = false;
            self.macros.record_key(key);
            return self.handle_window_key(key);
        }
        if self.can_start_window_prefix(key) {
            self.window_prefix = true;
            self.keymap.reset_pending();
            self.editor.apply(Action::CancelPending);
            self.macros.record_key(key);
            return Ok(false);
        }
        if self.terminal_focus {
            return self.handle_terminal_key(key);
        }
        if self.plugin_panel.is_focused() {
            if key.code == KeyCode::Char(':') {
                self.unfocus_plugin_panel();
            } else {
                return self.handle_plugin_panel_key(key);
            }
        }
        if self.debug_focus {
            if key.code == KeyCode::Char(':') {
                self.debug_focus = false;
            } else {
                return self.handle_debug_panel_key(key);
            }
        }
        if self.git_commit.has_pending_push() {
            return self.handle_git_push_confirmation(key);
        }
        if self.merge_conflict.has_pending_abort() {
            return self.handle_git_abort_confirmation(key);
        }
        if self.has_pending_branch_action() {
            return self.handle_pending_branch_key(key);
        }
        if self.file_ops.is_some() {
            return self.handle_file_op_key(key);
        }
        if self.pending_file_op.is_some() {
            return self.handle_pending_file_op_key(key);
        }
        if self.directory.has_pending() {
            return self.handle_directory_confirm_key(key);
        }
        if self.branch_prompt.is_some() {
            return self.handle_branch_prompt_key(key);
        }
        if let Some(result) = self.handle_diagnostic_popup_key(key)? {
            return Ok(result);
        }
        if self.hover.is_some() {
            if let Some(result) = self.handle_hover_key(key)? {
                return Ok(result);
            }
        }
        if self.pager.is_none() && self.conflict.is_some() {
            return self.handle_conflict_key(key);
        }
        if self.pager.is_none() && self.git_status.has_view() {
            return self.handle_git_status_key(key);
        }
        if self.rename.is_some() {
            return self.handle_rename_key(key);
        }
        if self.replace.is_some() {
            return self.handle_replace_key(key);
        }
        if self.symbol_picker.is_some() {
            return self.handle_symbol_picker_key(key);
        }
        if self.picker.is_some() {
            return self.handle_picker_key(key);
        }
        if self.code_actions.is_some() {
            return self.handle_code_action_key(key);
        }
        if self.message_prompt.is_some() {
            return self.handle_message_prompt_key(key);
        }
        if self.snippet_choices.is_some() && self.handle_snippet_choice_key(key) {
            return Ok(false);
        }
        if self.completion.is_some() {
            if let Some(result) = self.handle_completion_key(key)? {
                return Ok(result);
            }
        }
        if let Some(result) = self.handle_snippet_key(key) {
            return Ok(result);
        }
        if let Some(result) = self.handle_signature_key(key) {
            return Ok(result);
        }
        if self.explorer.is_focused() && !self.is_mapping_input(key) {
            return self.handle_explorer_key(key);
        }
        if self.handle_directory_key(key)? {
            return Ok(false);
        }
        if self.pager.is_none() && completion::is_completion_key(key) {
            return self.request_completion();
        }
        self.handle_mapped_key(key)
    }

    fn can_start_window_prefix(&self, key: KeyEvent) -> bool {
        if self.is_transient_overlay_active() || !window::is_window_prefix_key(key) {
            return false;
        }
        match self.focused_target() {
            FocusTarget::Editor(_) => self.editor.mode().is_normal_state(),
            FocusTarget::Terminal => !self.terminal.is_input_mode(),
            FocusTarget::Explorer | FocusTarget::Debug | FocusTarget::PluginPanel => true,
        }
    }

    fn is_mapping_input(&self, key: KeyEvent) -> bool {
        KeyContext::from_mode(self.editor.mode()).is_some_and(|context| {
            self.keymaps
                .is_pending_or_prefix(context, KeyChord::from_event(key))
        })
    }

    fn handle_mapped_key(&mut self, key: KeyEvent) -> Result<bool> {
        if !self.stops_macro_recording(key) {
            self.macros.record_key(key);
        }
        let revision = self.editor.buffer_revision();
        let result = self.process_key(key);
        if result.is_ok() {
            if self.editor.buffer_revision() != revision {
                self.lsp.sync_editor(&self.editor);
                self.after_buffer_key(key);
            }
            self.after_signature_key(key);
        }
        self.close_completion_on_mode_change();
        result
    }

    fn handle_picker_key(&mut self, key: KeyEvent) -> Result<bool> {
        let Some(mut session) = self.picker.take() else {
            return Ok(false);
        };
        if self.handle_quickfix_filter_key(&mut session, key) {
            self.picker = Some(session);
            return Ok(false);
        }
        let kind = session.picker().kind();
        if kind == PickerKind::GitLog {
            match self.handle_log_picker_key(&session, key)? {
                git_branch::LogKeyOutcome::Unhandled => {}
                git_branch::LogKeyOutcome::KeepOpen => {
                    self.picker = Some(session);
                    return Ok(false);
                }
                git_branch::LogKeyOutcome::Closed => return Ok(false),
            }
        }
        if kind == PickerKind::GitBranches && is_create_branch_key(key) {
            let base = selected_branch_ref(&session);
            self.picker = None;
            self.open_branch_prompt(base);
            return Ok(false);
        }
        if kind == PickerKind::GitBranches && is_delete_branch_key(key) {
            let branch = selected_branch_ref(&session);
            self.picker = None;
            if let Some(branch) = branch {
                return self.delete_branch_ref(&branch);
            }
            return Ok(false);
        }
        if kind == PickerKind::Files && is_new_file_key(key) {
            let directory = picker_directory(&session);
            self.picker = None;
            self.picker_new_file(directory);
            return Ok(false);
        }
        if kind == PickerKind::Files && is_rename_file_key(key) {
            let path = selected_picker_path(&session);
            self.picker = None;
            if let Some(path) = path {
                self.picker_rename_file(path);
            } else {
                self.show_message("Select a file to rename".to_string());
            }
            return Ok(false);
        }
        if kind == PickerKind::Files && is_delete_file_key(key) {
            let path = selected_picker_path(&session);
            self.picker = None;
            if let Some(path) = path {
                self.picker_delete_file(path);
            } else {
                self.show_message("Select a file to delete".to_string());
            }
            return Ok(false);
        }
        if is_replace_key(key) && kind == PickerKind::Grep {
            let query = session.picker().query().to_string();
            if query.is_empty() {
                self.show_message("Type a search pattern first".to_string());
                self.picker = Some(session);
                return Ok(false);
            }
            self.replace = Some(ReplaceSession::from_query(
                session.root().to_path_buf(),
                &query,
                self.events.wake(),
            ));
            return Ok(false);
        }
        let outcome = session.handle_key(key);
        match outcome {
            kawi_picker::PickerOutcome::Cancel => Ok(false),
            kawi_picker::PickerOutcome::Open(row) => self.activate_picker_row(session, row),
            _ => {
                self.picker = Some(session);
                Ok(false)
            }
        }
    }

    fn handle_replace_key(&mut self, key: KeyEvent) -> Result<bool> {
        let Some(mut session) = self.replace.take() else {
            return Ok(false);
        };
        match session.handle_key(key) {
            ReplaceOutcome::Cancel => Ok(false),
            ReplaceOutcome::Consumed => {
                self.replace = Some(session);
                Ok(false)
            }
            ReplaceOutcome::Apply(preview) => {
                let root = session.root().clone();
                match self.apply_replace_preview(&preview, &root) {
                    Ok(()) => {
                        self.show_message(format!(
                            "Replaced {} in {}",
                            kawi_tui::text::count_label(preview.matches, "match", "matches"),
                            kawi_tui::text::count_label(preview.files.len(), "file", "files")
                        ));
                        self.reveal_cursor();
                        Ok(false)
                    }
                    Err(message) => {
                        session.set_status(message);
                        self.replace = Some(session);
                        Ok(false)
                    }
                }
            }
        }
    }

    fn open_picker_row(
        &mut self,
        row: &kawi_picker::PickerRow,
        root: &Path,
    ) -> Result<(), Diagnostic> {
        if let Some(number) = row.buffer {
            if !self.editor.buffer_select(number) {
                return Err(
                    Diagnostic::error(format!("Buffer {number} does not exist")).with_code("E86")
                );
            }
            self.reveal_cursor();
            return Ok(());
        }
        let path = root.join(&row.path);
        self.open_file_location(
            &path,
            row.line.map(|line| line.saturating_sub(1)),
            row.column.map(|column| column.saturating_sub(1)),
        )
    }

    fn process_key(&mut self, key: KeyEvent) -> Result<bool> {
        if self.is_plugin_prompt_active() {
            return Ok(false);
        }
        if self.pager.is_some() {
            return self.handle_pager_key(key);
        }
        if self.handle_help_key(key)? {
            return Ok(false);
        }
        if key.code == KeyCode::Esc
            && self.editor.mode() == kawi_editor::Mode::Normal
            && self.lsp.cancel_pending()
        {
            return Ok(false);
        }
        if self.stops_macro_recording(key) {
            self.consume_macro_stop();
            return Ok(false);
        }
        if key.code == KeyCode::Esc
            && self.message.is_some()
            && self.editor.mode() == kawi_editor::Mode::Normal
            && !self.is_transient_overlay_active()
            && self.keymap.pending_keys().is_none()
            && self.keymaps.pending_text().is_none()
        {
            self.clear_message();
            return Ok(false);
        }
        self.handle_keymap_input(key)
    }

    fn handle_keymap_input(&mut self, key: KeyEvent) -> Result<bool> {
        let mode = self.editor.mode();
        let Some(context) = KeyContext::from_mode(mode) else {
            self.keymaps.clear_pending();
            let action = self.keymap.map(key, mode);
            return self.dispatch_action(action);
        };
        if self.keymap.owns_native_continuation() {
            let action = self.keymap.map(key, mode);
            return self.dispatch_action(action);
        }
        match self
            .keymaps
            .feed(KeyChord::from_event(key), context, Instant::now())
        {
            ResolveOutcome::Passthrough => {
                let action = self.keymap.map(key, mode);
                self.dispatch_action(action)
            }
            ResolveOutcome::Pending => Ok(false),
            ResolveOutcome::Command { command, modifiers } => {
                self.dispatch_resolved_command(command.command, command.args, &modifiers)
            }
            ResolveOutcome::Fallback(keys) => {
                self.schedule_fallback(keys, Some(key));
                Ok(false)
            }
            ResolveOutcome::Consumed => Ok(false),
        }
    }

    fn dispatch_resolved_command(
        &mut self,
        command: crate::command::CommandId,
        args: Option<toml::Value>,
        modifiers: &crate::keymap::InputModifiers,
    ) -> Result<bool> {
        self.apply_input_modifiers(modifiers);
        let result = self.dispatch_command_id(command, args);
        self.editor.apply(Action::CancelPending);
        result
    }

    fn apply_input_modifiers(&mut self, modifiers: &crate::keymap::InputModifiers) {
        for digit in modifiers.count_digits().chars() {
            if let Some(digit) = digit.to_digit(10) {
                self.editor.apply(Action::PushCount(digit as u8));
            }
        }
        if let Some(register) = modifiers.register() {
            self.editor.apply(Action::SelectRegister(register));
        }
    }

    fn dispatch_command_id(
        &mut self,
        id: crate::command::CommandId,
        args: Option<toml::Value>,
    ) -> Result<bool> {
        match self.commands.spec(id).map(|spec| spec.handler) {
            Some(CommandHandler::Action(action)) => self.dispatch_action(action),
            Some(CommandHandler::SendKeys) => self.handle_send_keys(args.as_ref()),
            Some(CommandHandler::Plugin(target)) => self.run_plugin_command(target, args),
            Some(CommandHandler::PluginCancel) => self.cancel_plugin_progress(),
            Some(CommandHandler::PluginPanel) => self.toggle_plugin_panel_focus(),
            Some(CommandHandler::LspStatus) => self.show_lsp_status(),
            Some(CommandHandler::LspStart) => self.start_lsp(),
            Some(CommandHandler::LspStop) => self.stop_lsp(),
            Some(CommandHandler::LspRestart) => self.restart_lsp(),
            Some(CommandHandler::Debug(command)) => self.handle_debug_builtin(command),
            Some(CommandHandler::Noop) | None => Ok(false),
        }
    }

    fn handle_send_keys(&mut self, args: Option<&toml::Value>) -> Result<bool> {
        const MAX_SEND_KEYS: usize = 100;
        const MAX_SEND_DEPTH: usize = 8;
        if self.send_keys_depth >= MAX_SEND_DEPTH {
            self.show_message("keys.send recursion limit reached".to_string());
            return Ok(false);
        }
        let Some(text) = send_keys_text(args) else {
            self.show_message("keys.send requires a keys argument".to_string());
            return Ok(false);
        };
        let keys = match KeySequence::parse(&text, &self.leaders) {
            Ok(keys) => keys,
            Err(error) => {
                self.show_message(format!("keys.send: {error}"));
                return Ok(false);
            }
        };
        if keys.len() > MAX_SEND_KEYS {
            self.show_message("keys.send accepts at most 100 keys".to_string());
            return Ok(false);
        }
        let events = keys
            .chords()
            .iter()
            .map(|chord| chord.to_event())
            .collect::<Vec<_>>();
        if events.is_empty() {
            return Ok(false);
        }
        self.send_keys_depth += 1;
        self.synthetic.push_send_keys(events);
        Ok(false)
    }

    fn mapping_wait_timeout(&self) -> Option<Duration> {
        if self.synthetic.is_active() {
            return None;
        }
        self.keymaps.timeout_in(Instant::now())
    }

    fn flush_mapping_timeout(&mut self) -> Result<Option<bool>> {
        if self.synthetic.is_active() {
            return Ok(None);
        }
        let context = KeyContext::from_mode(self.editor.mode());
        if context != self.keymaps.pending_context() {
            self.keymaps.clear_pending();
            return Ok(None);
        }
        match self.keymaps.take_timeout(Instant::now()) {
            Some(ResolveOutcome::Command { command, modifiers }) => {
                if self.dispatch_resolved_command(command.command, command.args, &modifiers)? {
                    return Ok(Some(true));
                }
                let advance = self.advance_synthetic_input()?;
                Ok(Some(advance.quit))
            }
            Some(ResolveOutcome::Fallback(keys)) => {
                self.schedule_fallback(keys, None);
                let advance = self.advance_synthetic_input()?;
                Ok(Some(advance.quit))
            }
            _ => Ok(None),
        }
    }

    fn handle_pager_key(&mut self, key: KeyEvent) -> Result<bool> {
        self.pager = None;
        if is_pager_dismiss(key) {
            return Ok(false);
        }
        let action = self.keymap.map(key, self.editor.mode());
        self.dispatch_action(action)
    }

    fn dispatch_action(&mut self, action: Action) -> Result<bool> {
        match action {
            Action::Quit => self.handle_quit(),
            Action::Save => self.handle_save(false),
            Action::ExecuteCommand => self.handle_execute(),
            Action::Undo => self.handle_undo(),
            Action::Redo => self.handle_redo(),
            Action::UndoOlder => self.handle_undo_older(false),
            Action::UndoNewer => self.handle_undo_older(true),
            Action::NextMatch => self.handle_next_match(),
            Action::PrevMatch => self.handle_prev_match(),
            Action::ConfirmSearch => self.handle_confirm_search(),
            Action::SearchWordForward => self.handle_search_word(true),
            Action::SearchWordBackward => self.handle_search_word(false),
            Action::JumpOlder => self.handle_jump(true),
            Action::JumpNewer => self.handle_jump(false),
            Action::JumpToMark { name, line_wise } => self.handle_mark_jump(name, line_wise),
            Action::JumpToPrevious { line_wise } => self.handle_previous_jump(line_wise),
            Action::DeleteToMark { name, line_wise } => {
                self.handle_mark_operator(MarkOperator::Delete, name, line_wise)
            }
            Action::ChangeToMark { name, line_wise } => {
                self.handle_mark_operator(MarkOperator::Change, name, line_wise)
            }
            Action::YankToMark { name, line_wise } => {
                self.handle_mark_operator(MarkOperator::Yank, name, line_wise)
            }
            Action::EditAlternate => self.handle_alternate(),
            Action::OpenFilePicker => self.open_picker(PickerKind::Files),
            Action::OpenGrepPicker => self.open_picker(PickerKind::Grep),
            Action::OpenGrepWordPicker => self.open_grep_word_picker(),
            Action::OpenBufferPicker => self.open_picker(PickerKind::Buffers),
            Action::OpenReplacePicker => self.open_replace_picker(),
            Action::OpenDocumentSymbols => self.open_document_symbols(),
            Action::OpenWorkspaceSymbols => self.open_workspace_symbols(),
            Action::GitNextHunk => self.handle_git_navigation(true),
            Action::GitPrevHunk => self.handle_git_navigation(false),
            Action::DiagnosticNext => self.handle_diagnostic_navigation(true),
            Action::DiagnosticPrev => self.handle_diagnostic_navigation(false),
            Action::ShowDiagnostic => self.show_diagnostic_popup(),
            Action::GotoDefinition => self.request_definition(),
            Action::ShowReferences => self.request_references(),
            Action::Hover => self.request_hover(),
            Action::Rename => self.request_rename(),
            Action::CodeAction => self.request_code_actions(),
            Action::Format => self.request_format(),
            Action::GitStageHunk => self.handle_git_stage_hunk(),
            Action::GitUndoStage => self.handle_git_undo_stage(),
            Action::GitStageBuffer => self.handle_git_stage_buffer(),
            Action::GitPreviewHunk => self.handle_git_preview_hunk(),
            Action::GitDiff => self.handle_git_diff(),
            Action::GitConflictNext => self.handle_merge_conflict_navigation(true),
            Action::GitConflictPrev => self.handle_merge_conflict_navigation(false),
            Action::GitConflictOurs => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Ours)
            }
            Action::GitConflictTheirs => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Theirs)
            }
            Action::GitConflictBoth => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Both)
            }
            Action::TaskList => self.handle_task_command(TaskCommand::List),
            Action::TaskRerun => self.handle_task_command(TaskCommand::Rerun),
            Action::TaskCancel => self.handle_task_command(TaskCommand::Cancel),
            Action::TaskOutput => self.handle_task_command(TaskCommand::Output),
            Action::QuickfixNext => self.handle_quickfix_command(QuickfixCommand::Next),
            Action::QuickfixPrev => self.handle_quickfix_command(QuickfixCommand::Previous),
            Action::QuickfixOpen => self.handle_quickfix_command(QuickfixCommand::Open),
            Action::ToggleTerminal => self.toggle_terminal(),
            Action::ToggleExplorer => {
                self.toggle_explorer();
                Ok(false)
            }
            Action::FocusExplorer => {
                self.focus_explorer();
                Ok(false)
            }
            Action::FocusLeft => {
                self.focus_direction(FocusDirection::Left);
                Ok(false)
            }
            Action::FocusRight => {
                self.focus_direction(FocusDirection::Right);
                Ok(false)
            }
            Action::FocusUp => {
                self.focus_direction(FocusDirection::Up);
                Ok(false)
            }
            Action::FocusDown => {
                self.focus_direction(FocusDirection::Down);
                Ok(false)
            }
            Action::FocusEditor => {
                self.focus_editor();
                Ok(false)
            }
            Action::RevealInExplorer => {
                self.reveal_current_in_explorer();
                Ok(false)
            }
            Action::OpenParentDirectory => {
                self.open_directory_parent();
                Ok(false)
            }
            Action::Noop => self.handle_noop(),
            Action::StartMacroRecording(register) => {
                self.start_macro_recording(register);
                Ok(false)
            }
            Action::RunMacro(register) => self.run_macro(register),
            Action::RepeatLastMacro => self.repeat_last_macro(),
            Action::RepeatRecordedMacro => self.repeat_recorded_macro(),
            Action::ExecuteLastCommand => self.execute_last_command(),
            Action::MacroRegisterError(register) => {
                self.report_macro_register_error(register);
                Ok(false)
            }
            _ => self.handle_engine_action(action),
        }
    }

    fn handle_save(&mut self, force: bool) -> Result<bool> {
        self.request_save(force, save::SaveAfter::None, true);
        Ok(false)
    }

    fn write_as_and_report(&mut self, name: &str, force: bool) -> bool {
        match self.editor.write_as(name, force) {
            Ok(outcome) => {
                let report = written_report(name, outcome);
                self.persist_undo(self.editor.buffer_number());
                self.record_saved_buffer();
                self.lsp.refresh(&self.editor);
                self.lsp.save();
                self.sync_language_settings();
                self.sync_watched_files();
                self.refresh_git_status();
                self.show_message(report);
                true
            }
            Err(error) => self.report_error(file_error(error)),
        }
    }

    fn report_error(&mut self, diagnostic: Diagnostic) -> bool {
        self.show_diagnostic(diagnostic);
        false
    }

    fn handle_undo(&mut self) -> Result<bool> {
        if !self.editor.undo() {
            self.show_message("Already at oldest change".to_string());
        }
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_redo(&mut self) -> Result<bool> {
        if !self.editor.redo() {
            self.show_message("Already at newest change".to_string());
        }
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_next_match(&mut self) -> Result<bool> {
        let outcome = self.editor.next_match();
        self.report_outcome(Some(outcome));
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_prev_match(&mut self) -> Result<bool> {
        let outcome = self.editor.prev_match();
        self.report_outcome(Some(outcome));
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_confirm_search(&mut self) -> Result<bool> {
        let outcome = self.editor.confirm_search();
        self.report_outcome(outcome);
        self.reveal_cursor();
        Ok(false)
    }

    fn report_outcome(&mut self, outcome: Option<SearchOutcome>) {
        match outcome {
            None | Some(SearchOutcome::Found { .. }) => self.clear_message(),
            Some(SearchOutcome::Missing) => self.show_diagnostic(search_missing(&self.editor)),
        }
    }

    fn handle_noop(&mut self) -> Result<bool> {
        Ok(false)
    }

    fn dismiss_lsp_menu(&mut self) {
        self.completion_auto.cancel();
        if self.completion.take().is_some() {
            self.lsp.cancel_completion();
            self.lsp.cancel_completion_resolve();
        }
        if self.code_actions.take().is_some() {
            self.lsp.cancel_code_actions();
        }
        if let Some(session) = self.message_prompt.take() {
            self.answer_show_message(&session, None);
        }
        self.hover = None;
        self.diagnostic_popup = None;
        self.hide_signature();
    }

    fn refresh_picker(&mut self) -> bool {
        self.picker.as_mut().is_some_and(PickerSession::refresh)
    }

    fn refresh_replace(&mut self) -> bool {
        self.replace.as_mut().is_some_and(ReplaceSession::refresh)
    }

    fn open_picker(&mut self, kind: PickerKind) -> Result<bool> {
        let root = self.picker_root();
        let wake = self.events.wake();
        self.picker = Some(match kind {
            PickerKind::Files => PickerSession::files(root, wake),
            PickerKind::Grep => PickerSession::grep(root, None, wake),
            PickerKind::Buffers => PickerSession::buffers(root, self.buffer_picker_rows()),
            PickerKind::Locations => PickerSession::locations(root, "Locations", Vec::new()),
            PickerKind::Symbols | PickerKind::WorkspaceSymbols => return Ok(false),
            PickerKind::GitBranches | PickerKind::GitLog | PickerKind::GitCommitFiles => {
                return Ok(false);
            }
        });
        Ok(false)
    }

    fn open_replace_picker(&mut self) -> Result<bool> {
        let root = self.picker_root();
        self.replace = Some(ReplaceSession::new(root, self.events.wake()));
        Ok(false)
    }

    fn open_grep_word_picker(&mut self) -> Result<bool> {
        let Some(word) = self.editor.word_under_cursor() else {
            self.show_error_code("E348", "No string under cursor".to_string());
            return Ok(false);
        };
        let root = self.picker_root();
        self.picker = Some(PickerSession::grep(root, Some(&word), self.events.wake()));
        Ok(false)
    }

    fn picker_root(&self) -> std::path::PathBuf {
        let start = if self.editor.has_file() {
            Path::new(self.editor.filename())
                .parent()
                .map(Path::to_path_buf)
        } else {
            None
        };
        let start = start.unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        kawi_picker::project_root(&start)
    }

    fn buffer_picker_rows(&self) -> Vec<(usize, String)> {
        self.editor
            .buffer_numbers()
            .into_iter()
            .filter_map(|number| {
                self.editor
                    .buffer_name(number)
                    .map(|name| (number, name.to_string()))
            })
            .collect()
    }

    fn handle_pick_command(&mut self, command: PickerCommand) -> Result<bool> {
        match command {
            PickerCommand::Files => self.open_picker(PickerKind::Files),
            PickerCommand::Grep => self.open_picker(PickerKind::Grep),
            PickerCommand::Buffers => self.open_picker(PickerKind::Buffers),
            PickerCommand::Replace => self.open_replace_picker(),
            PickerCommand::Symbols => self.open_document_symbols(),
            PickerCommand::WorkspaceSymbols => self.open_workspace_symbols(),
        }
    }

    fn handle_paste(&mut self, text: String) -> Result<bool> {
        if self.is_plugin_prompt_active() {
            return Ok(false);
        }
        if self.paste_plugin_settings(&text) {
            return Ok(false);
        }
        if !self.has_native_dialog_active() {
            if self.paste_plugin_ui(&text) {
                return Ok(false);
            }
            if self.paste_plugin_overlay(&text) {
                return Ok(false);
            }
        }
        self.window_prefix = false;
        self.diagnostic_popup = None;
        if self.handle_terminal_paste(&text) {
            return Ok(false);
        }
        if self.paste_file_op(&text) {
            return Ok(false);
        }
        if self.paste_rename(&text) {
            return Ok(false);
        }
        if self.paste_branch_prompt(&text) {
            return Ok(false);
        }
        if let Some(session) = self.replace.as_mut() {
            session.paste(&text);
            return Ok(false);
        }
        if let Some(session) = self.symbol_picker.as_mut() {
            match session.paste(&text, &self.editor, &mut self.lsp) {
                Ok(()) => return Ok(false),
                Err(message) => {
                    self.show_message(message);
                    return Ok(false);
                }
            }
        }
        if let Some(session) = self.picker.as_mut() {
            session.paste(&text);
            return Ok(false);
        }
        if self.pager.is_some() {
            return Ok(false);
        }
        self.dismiss_lsp_menu();
        self.editor.paste(&text);
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_engine_action(&mut self, action: Action) -> Result<bool> {
        self.editor.apply(action);
        self.exit_operator_for_flavor(action);
        self.reveal_cursor();
        Ok(false)
    }

    fn exit_operator_for_flavor(&mut self, action: Action) {
        if !self.keymap.operator_exits_visual() {
            return;
        }
        if !is_operator(action) {
            return;
        }
        self.editor.apply(Action::ExitVisual);
    }

    fn handle_git_command(&mut self, command: GitCommand) -> Result<bool> {
        match command {
            GitCommand::Status => {
                self.open_git_status();
                Ok(false)
            }
            GitCommand::Branches => self.open_branch_picker(),
            GitCommand::Log { file, grep, author } => self.open_log_picker(file, grep, author),
            GitCommand::Switch { target } => self.handle_switch_command(&target),
            GitCommand::CreateBranch { name, base } => self.create_branch(&name, base.as_deref()),
            GitCommand::DeleteBranch { name, force } => self.delete_branch(&name, force),
            GitCommand::Commit { all } => self.start_git_commit(all),
            GitCommand::Amend { staged } => self.start_git_amend(staged),
            GitCommand::Push { force } => self.start_git_push(force),
            GitCommand::Fetch => self.start_git_fetch(),
            GitCommand::NextHunk => self.handle_git_navigation(true),
            GitCommand::PrevHunk => self.handle_git_navigation(false),
            GitCommand::StageHunk => self.handle_git_stage_hunk(),
            GitCommand::UndoStage => self.handle_git_undo_stage(),
            GitCommand::StageBuffer => self.handle_git_stage_buffer(),
            GitCommand::PreviewHunk => self.handle_git_preview_hunk(),
            GitCommand::Diff => self.handle_git_diff(),
            GitCommand::Refresh => self.handle_git_refresh(),
            GitCommand::NextConflict => self.handle_merge_conflict_navigation(true),
            GitCommand::PrevConflict => self.handle_merge_conflict_navigation(false),
            GitCommand::ConflictOurs => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Ours)
            }
            GitCommand::ConflictTheirs => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Theirs)
            }
            GitCommand::ConflictBoth => {
                self.handle_merge_conflict_choice(kawi_git::ConflictChoice::Both)
            }
            GitCommand::Continue => self.handle_git_continue(),
            GitCommand::Abort => self.handle_git_abort(),
        }
    }

    fn git_unavailable_diagnostic(&self) -> Diagnostic {
        if !self.editor.has_file() {
            return Diagnostic::error("No file name").with_code("E32");
        }
        if self.git_loading {
            return Diagnostic::information("Loading git status");
        }
        Diagnostic::error(
            self.git_error
                .clone()
                .unwrap_or_else(|| "No git repository for this file".to_string()),
        )
        .with_source(DiagnosticSource::Git)
    }

    fn handle_git_navigation(&mut self, forward: bool) -> Result<bool> {
        let row = self.editor.row();
        let nav = self.git.as_ref().and_then(|session| {
            if forward {
                session.next(row)
            } else {
                session.prev(row)
            }
        });
        let Some(nav) = nav else {
            if self.git.is_some() {
                self.show_message("No hunks".to_string());
            } else {
                self.show_diagnostic(self.git_unavailable_diagnostic());
            }
            return Ok(false);
        };
        self.editor.apply(Action::JumpTo(nav.row, 0));
        self.editor.apply(Action::MoveToFirstNonBlank);
        self.reveal_cursor();
        self.show_message(format!("Hunk {} of {}", nav.index, nav.total));
        Ok(false)
    }

    fn handle_diagnostic_navigation(&mut self, forward: bool) -> Result<bool> {
        let Some(path) = self.problem_path() else {
            self.show_message("No diagnostics".to_string());
            return Ok(false);
        };
        let navigation =
            self.problems
                .navigate_lsp(&path, self.editor.row(), self.editor.col(), forward);
        let Some(navigation) = navigation else {
            self.show_message("No diagnostics".to_string());
            return Ok(false);
        };
        self.editor.record_jump();
        self.editor
            .apply(Action::JumpTo(navigation.row, navigation.column));
        self.reveal_cursor();
        self.show_message(format!(
            "{} {} of {}: {}",
            navigation.severity.label(),
            navigation.index,
            navigation.total,
            lsp::one_line(&navigation.message)
        ));
        Ok(false)
    }

    fn handle_git_stage_hunk(&mut self) -> Result<bool> {
        self.sync_git();
        let row = self.editor.row();
        let lines = self.editor.text_lines();
        let revision = self.editor.buffer_revision();
        let Some(session) = self.git.as_mut() else {
            self.show_diagnostic(self.git_unavailable_diagnostic());
            return Ok(false);
        };
        match session.stage_hunk(row, &lines, revision) {
            Ok(GitStage::Staged) => self.show_success("Staged hunk".to_string()),
            Ok(GitStage::Unstaged) => self.show_success("Unstaged hunk".to_string()),
            Err(error) => self.show_source_failure(DiagnosticSource::Git, error),
        }
        Ok(false)
    }

    fn handle_git_undo_stage(&mut self) -> Result<bool> {
        self.sync_git();
        let lines = self.editor.text_lines();
        let revision = self.editor.buffer_revision();
        let Some(session) = self.git.as_mut() else {
            self.show_diagnostic(self.git_unavailable_diagnostic());
            return Ok(false);
        };
        match session.undo_stage(&lines, revision) {
            Ok(()) => self.show_success("Undid staged hunk".to_string()),
            Err(error) => self.show_source_failure(DiagnosticSource::Git, error),
        }
        Ok(false)
    }

    fn handle_git_stage_buffer(&mut self) -> Result<bool> {
        self.sync_git();
        let lines = self.editor.text_lines();
        let revision = self.editor.buffer_revision();
        let Some(session) = self.git.as_mut() else {
            self.show_diagnostic(self.git_unavailable_diagnostic());
            return Ok(false);
        };
        match session.stage_buffer(&lines, revision) {
            Ok(()) => self.show_success("Staged file".to_string()),
            Err(error) => self.show_source_failure(DiagnosticSource::Git, error),
        }
        Ok(false)
    }

    fn handle_git_preview_hunk(&mut self) -> Result<bool> {
        self.sync_git();
        let row = self.editor.row();
        let Some(session) = self.git.as_ref() else {
            self.show_diagnostic(self.git_unavailable_diagnostic());
            return Ok(false);
        };
        match session.preview_hunk(row) {
            Ok(lines) => self.show_pager(lines),
            Err(error) => self.show_source_failure(DiagnosticSource::Git, error),
        }
        Ok(false)
    }

    fn handle_git_refresh(&mut self) -> Result<bool> {
        self.reload_git();
        Ok(false)
    }

    fn handle_git_diff(&mut self) -> Result<bool> {
        self.sync_git();
        let lines = self
            .git
            .as_ref()
            .map(GitSession::diff_lines)
            .unwrap_or_default();
        if lines.is_empty() {
            if self.git.is_some() {
                self.show_message("No changes".to_string());
            } else {
                self.show_diagnostic(self.git_unavailable_diagnostic());
            }
        } else {
            self.show_pager(lines);
        }
        Ok(false)
    }

    fn run_command(&mut self, command: Command) -> Result<bool> {
        let result = self.dispatch_command(command);
        self.editor.reveal_cursor_horizontally();
        result
    }

    fn dispatch_command(&mut self, command: Command) -> Result<bool> {
        match command {
            Command::Write { force } => self.handle_save(force),
            Command::Quit => self.handle_quit(),
            Command::WriteQuit { force } => self.handle_write_quit(force),
            Command::Cquit => self.handle_cquit(),
            Command::ForceQuit => self.handle_force_quit(),
            Command::ForceQuitAll => self.handle_force_quit_all(),
            Command::QuitAll => self.handle_quit_all(),
            Command::WriteAll => self.handle_save_all(),
            Command::WriteQuitAll => self.handle_write_quit_all(),
            Command::Edit { name, force } => self.handle_edit(name, force),
            Command::WriteAs { name, force } => self.handle_write_as(name, force),
            Command::SaveAs { name, force } => self.handle_save_as_command(&name, force),
            Command::RenameFile {
                source,
                name,
                force,
            } => self.handle_rename_command(source.as_deref(), &name, force),
            Command::DeleteFile { path, force } => {
                self.handle_delete_command(path.as_deref(), force)
            }
            Command::DeleteBuffer { spec, force } => self.handle_delete_buffer(spec, force),
            Command::ListBuffers => self.handle_list_buffers(),
            Command::Marks => self.handle_marks(),
            Command::NextBuffer => self.handle_buffer_step(true),
            Command::PreviousBuffer => self.handle_buffer_step(false),
            Command::AlternateBuffer => self.handle_alternate(),
            Command::SelectBuffer(arg) => self.handle_select_buffer(&arg),
            Command::Split { vertical, name } => self.split_window(vertical, name),
            Command::NewWindow { vertical, name } => self.new_window(vertical, name),
            Command::CloseWindow => self.close_active_window(false),
            Command::OnlyWindow => self.only_window(),
            Command::Set { name, value } => self.handle_set(&name, value),
            Command::Pick(command) => self.handle_pick_command(command),
            Command::Git(command) => self.handle_git_command(command),
            Command::Task(command) => self.handle_task_command(command),
            Command::Quickfix(command) => self.handle_quickfix_command(command),
            Command::Lsp(command) => self.handle_lsp_command(command),
            Command::Debug(command) => self.handle_debug_command(command),
            Command::Explorer(command) => self.handle_explorer_command(command),
            Command::Terminal { command, vertical } => {
                let layout = if vertical {
                    terminal_ui::TerminalLayout::Vertical
                } else {
                    terminal_ui::TerminalLayout::Horizontal
                };
                self.open_terminal(command, layout)
            }
            Command::Conflict => self.handle_conflict_command(),
            Command::Format => self.request_format(),
            Command::Help { topic } => self.handle_help(topic.as_deref()),
            Command::Health { topic } => self.handle_health(topic.as_deref()),
            Command::Undo(command) => self.handle_undo_command(command),
            Command::Messages { clear } => self.handle_messages_command(clear),
            Command::Substitute(command) => match self.editor.substitute_command(&command) {
                Ok(message) => {
                    if let Some(message) = message {
                        self.show_message(message);
                    }
                    self.reveal_cursor();
                    Ok(false)
                }
                Err(message) => {
                    self.show_message(message);
                    Ok(false)
                }
            },
            Command::Map { text } => {
                let _ = self.handle_map_command(&text)?;
                Ok(false)
            }
            Command::Plugin { text } => {
                self.handle_plugin_command(&text);
                Ok(false)
            }
        }
    }

    fn handle_search_word(&mut self, forward: bool) -> Result<bool> {
        if let Err(error) = self.editor.search_word(forward) {
            self.show_diagnostic(file_error(error));
        }
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_write_quit(&mut self, force: bool) -> Result<bool> {
        self.request_save(force, save::SaveAfter::Quit, true);
        Ok(false)
    }

    fn handle_quit(&mut self) -> Result<bool> {
        self.quit_or_close(false)
    }

    fn handle_force_quit(&mut self) -> Result<bool> {
        self.quit_or_close(true)
    }

    fn quit_or_close(&mut self, force: bool) -> Result<bool> {
        if self.windows.len() > 1 {
            return self.close_active_window(force);
        }
        if self.git_commit.editor_buffer() == Some(self.editor.buffer_number()) {
            self.finish_git_editor_for_buffer(self.editor.buffer_number());
            return Ok(false);
        }
        if force {
            self.discard_recovery_buffers();
            return Ok(true);
        }
        if !self.editor.has_unsaved() {
            return Ok(true);
        }
        self.show_error_code("E37", "No write since last change".to_string());
        Ok(false)
    }

    fn handle_force_quit_all(&mut self) -> Result<bool> {
        self.discard_recovery_buffers();
        Ok(true)
    }

    fn handle_quit_all(&mut self) -> Result<bool> {
        if !self.editor.has_unsaved() {
            return Ok(true);
        }
        self.show_error_code("E37", "No write since last change".to_string());
        Ok(false)
    }

    fn handle_edit(&mut self, name: Option<String>, force: bool) -> Result<bool> {
        if name.as_deref() == Some("#") {
            return self.handle_alternate();
        }
        if let Some(name) = name.as_deref() {
            let target = file_ops::absolute_path(name);
            if target.is_dir() {
                self.open_directory_path(&target, true);
                self.reveal_cursor();
                return Ok(false);
            }
        } else if let Some(number) = self.directory_buffer_number() {
            let reload = if force {
                self.start_directory_force_reload(number)
            } else {
                self.start_directory_reload(number)
            };
            if let Err(message) = reload {
                self.show_message(message);
            }
            self.reveal_cursor();
            return Ok(false);
        }
        match self.editor.edit_file(name.as_deref(), force) {
            Ok(()) => {
                self.reveal_cursor();
                Ok(false)
            }
            Err(error) => {
                self.show_diagnostic(file_error(error));
                Ok(false)
            }
        }
    }

    fn handle_list_buffers(&mut self) -> Result<bool> {
        self.show_report(self.editor.buffer_list());
        Ok(false)
    }

    fn handle_marks(&mut self) -> Result<bool> {
        let listing = self.editor.marks_listing(self.editor.viewport().width());
        self.show_report(listing);
        Ok(false)
    }

    fn handle_mark_jump(&mut self, name: char, line_wise: bool) -> Result<bool> {
        if let Err(error) = self.editor.jump_to_mark(name, line_wise) {
            self.show_diagnostic(file_error(error));
        }
        Ok(false)
    }

    fn handle_previous_jump(&mut self, line_wise: bool) -> Result<bool> {
        if let Err(error) = self.editor.jump_to_previous(line_wise) {
            self.show_diagnostic(file_error(error));
        }
        Ok(false)
    }

    fn handle_mark_operator(
        &mut self,
        operator: MarkOperator,
        name: char,
        line_wise: bool,
    ) -> Result<bool> {
        let outcome = match operator {
            MarkOperator::Delete => self.editor.delete_to_mark(name, line_wise),
            MarkOperator::Change => self.editor.change_to_mark(name, line_wise),
            MarkOperator::Yank => self.editor.yank_to_mark(name, line_wise),
        };
        if let Err(error) = outcome {
            self.show_diagnostic(file_error(error));
        }
        Ok(false)
    }

    fn handle_buffer_step(&mut self, forward: bool) -> Result<bool> {
        if forward {
            self.editor.buffer_next();
        } else {
            self.editor.buffer_previous();
        }
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_alternate(&mut self) -> Result<bool> {
        self.editor.buffer_alternate();
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_select_buffer(&mut self, arg: &str) -> Result<bool> {
        let outcome = match arg.parse::<usize>() {
            Ok(number) => {
                if self.editor.buffer_select(number) {
                    Ok(())
                } else {
                    Err(kawi_editor::BufferError::Missing(number))
                }
            }
            Err(_) => self.editor.buffer_select_pattern(arg),
        };
        if let Err(error) = outcome {
            self.show_diagnostic(buffer_error(error));
        }
        self.reveal_cursor();
        Ok(false)
    }

    fn handle_write_as(&mut self, name: String, force: bool) -> Result<bool> {
        self.handle_write_as_target(&name, force);
        Ok(false)
    }

    fn handle_delete_buffer(&mut self, spec: Option<String>, force: bool) -> Result<bool> {
        match self.editor.buffer_delete(spec.as_deref(), force) {
            Ok(()) => {
                self.persist_clean_undos();
                self.reconcile_unlisted_buffers();
                let listed = self.editor.buffer_numbers();
                let cancelled = self.directory_loading.retain_listed(&listed);
                self.directory.retain_listed(&listed);
                for number in cancelled {
                    self.editor.set_buffer_readonly(number, false);
                }
                self.reveal_cursor();
            }
            Err(error) => self.show_diagnostic(buffer_error(error)),
        }
        Ok(false)
    }

    fn reconcile_unlisted_buffers(&mut self) {
        let mut listed = self.editor.buffer_numbers();
        listed.extend(
            self.editor
                .all_buffer_numbers()
                .into_iter()
                .filter(|number| self.editor.buffer_is_internal(*number).unwrap_or(false)),
        );
        if self
            .git_commit
            .editor_buffer()
            .is_some_and(|buffer| !listed.contains(&buffer))
        {
            self.abort_git_editor();
        }
        let fallback = self.editor.buffer_number();
        if self.windows.replace_unlisted_buffers(&listed, fallback) == 0 {
            return;
        }
        self.sync_active_window();
        self.refresh_window_sizes();
        self.reveal_cursor();
    }

    fn handle_jump(&mut self, older: bool) -> Result<bool> {
        let outcome = if older {
            self.editor.jump_older()
        } else {
            self.editor.jump_newer()
        };
        if let Err(error) = outcome {
            self.show_diagnostic(file_error(error));
        }
        self.reveal_cursor();
        Ok(false)
    }
}

pub(super) fn compact_error(error: &str) -> String {
    error.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn replace_stage(stage: ReplaceStage) -> kawi_tui::frame::ReplaceStage {
    match stage {
        ReplaceStage::Search => kawi_tui::frame::ReplaceStage::Search,
        ReplaceStage::Replacement => kawi_tui::frame::ReplaceStage::Replacement,
        ReplaceStage::Preview => kawi_tui::frame::ReplaceStage::Preview,
    }
}

fn shortest_timeout(
    left: Option<std::time::Duration>,
    right: Option<std::time::Duration>,
) -> Option<std::time::Duration> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (Some(timeout), None) | (None, Some(timeout)) => Some(timeout),
        (None, None) => None,
    }
}

fn event_needs_redraw(event: &Event) -> bool {
    match event {
        Event::Key(_) | Event::Resize(_, _) | Event::Paste(_) => true,
        Event::FocusGained | Event::FocusLost => true,
        Event::Mouse(mouse) => !matches!(mouse.kind, MouseEventKind::Moved),
    }
}

fn send_keys_text(args: Option<&toml::Value>) -> Option<String> {
    match args? {
        toml::Value::String(text) => Some(text.clone()),
        toml::Value::Table(table) => table.get("keys")?.as_str().map(str::to_string),
        _ => None,
    }
}

fn frame_search_spans(spans: &[MatchSpan]) -> Vec<SearchSpan> {
    spans.iter().map(frame_search_span).collect()
}

fn frame_search_span(span: &MatchSpan) -> SearchSpan {
    SearchSpan {
        row: span.row,
        start: span.start,
        end: span.end,
        current: span.current,
    }
}

fn search_missing(editor: &Editor) -> Diagnostic {
    if editor.search_pattern().is_empty() {
        return Diagnostic::error("No previous regular expression").with_code("E35");
    }
    Diagnostic::error(format!("Pattern not found: {}", editor.search_pattern())).with_code("E486")
}

fn written_report(name: &str, outcome: kawi_editor::WriteOutcome) -> String {
    let new = if outcome.created { " [New]" } else { "" };
    format!(
        "\"{name}\"{new} {}L, {}B written",
        outcome.lines, outcome.bytes
    )
}

fn is_operator(action: Action) -> bool {
    matches!(
        action,
        Action::DeleteSelection
            | Action::YankSelection
            | Action::PasteOverSelection
            | Action::DeleteLines
            | Action::YankLines
            | Action::ShiftRight
            | Action::ShiftLeft
            | Action::Reindent
            | Action::ToggleCase
            | Action::Lowercase
            | Action::Uppercase
            | Action::ReplaceSelection(_)
    )
}

fn buffer_error(error: kawi_editor::BufferError) -> Diagnostic {
    match error {
        kawi_editor::BufferError::Missing(number) => {
            Diagnostic::error(format!("Buffer {number} does not exist")).with_code("E86")
        }
        kawi_editor::BufferError::NotFound(spec) => {
            Diagnostic::error(format!("No matching buffer for {spec}")).with_code("E94")
        }
        kawi_editor::BufferError::Ambiguous(spec) => {
            Diagnostic::error(format!("More than one match for {spec}")).with_code("E93")
        }
        kawi_editor::BufferError::NoWrite(number) => Diagnostic::error(format!(
            "No write since last change for buffer {number} (add ! to override)"
        ))
        .with_code("E89"),
    }
}

fn is_new_file_key(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('a')
}

fn is_rename_file_key(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('r')
}

fn is_delete_file_key(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('d')
}

fn selected_picker_path(session: &PickerSession) -> Option<PathBuf> {
    let index = session.picker().selected()?;
    let row = session.picker().rows().get(index)?;
    Some(session.root().join(&row.path))
}

fn picker_directory(session: &PickerSession) -> PathBuf {
    selected_picker_path(session)
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| session.root().to_path_buf())
}

fn is_create_branch_key(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('b')
}

fn is_delete_branch_key(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('d')
}

fn selected_branch_ref(session: &PickerSession) -> Option<String> {
    let row = session
        .picker()
        .selected()
        .and_then(|index| session.picker().rows().get(index))?;
    Some(row.path.clone())
}

pub(super) fn pager_lines(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for line in text.split('\n') {
        if line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut len = 0;
        for ch in line.chars() {
            if len == width {
                lines.push(std::mem::take(&mut current));
                len = 0;
            }
            current.push(ch);
            len += 1;
        }
        lines.push(current);
    }
    lines
}

fn is_pager_dismiss(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Enter | KeyCode::Esc)
        || matches!(key.code, KeyCode::Char(' ') | KeyCode::Char('q'))
        || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
}

fn file_error(error: kawi_editor::EditError) -> Diagnostic {
    match error {
        kawi_editor::EditError::NoName => Diagnostic::no_file_name(),
        kawi_editor::EditError::NoWrite => {
            Diagnostic::error("No write since last change (add ! to override)").with_code("E37")
        }
        kawi_editor::EditError::FileExists => {
            Diagnostic::error("File exists (add ! to override)").with_code("E13")
        }
        kawi_editor::EditError::CannotOpen(name) => {
            Diagnostic::error(format!("Can't open file {name}")).with_code("E484")
        }
        kawi_editor::EditError::Io(message) => Diagnostic::error(message),
        kawi_editor::EditError::InvalidMark => {
            Diagnostic::error("Mark has invalid line number").with_code("E19")
        }
        kawi_editor::EditError::MarkNotSet => Diagnostic::error("Mark not set").with_code("E20"),
        kawi_editor::EditError::NoString => {
            Diagnostic::error("No string under cursor").with_code("E348")
        }
        kawi_editor::EditError::InvalidEdit => {
            Diagnostic::error("Invalid text edit").with_code("E474")
        }
        kawi_editor::EditError::StaleRevision => {
            Diagnostic::error("Stale buffer revision").with_code("E474")
        }
    }
}

#[cfg(test)]
mod tests {
    // NOTE(probes): nvim verification lessons. Run one insert entry per
    // `:normal` call because later entries are dropped, end insert-ending
    // sequences with a real Esc because stopinsert also moves the cursor
    // left, and keep every motion succeeding because :normal aborts the
    // rest of the keys after a failed one.
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use kawi_editor::Mode;
    use std::time::Duration;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn set_command(name: &str, value: &str) -> Command {
        Command::Set {
            name: name.to_string(),
            value: kawi_editor::SetValue::Assign(Some(value.to_string())),
        }
    }

    fn press(column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn drag(column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn wheel_down() -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn wheel_right() -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ScrollRight,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn wheel_right_page() -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ScrollRight,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::SHIFT,
        }
    }

    #[test]
    fn early_wake_does_not_finish_deferred_editor_sync() {
        let mut app = App::new(Buffer::from_string("a\nb\n"), Flavor::Vim);
        app.schedule_deferred_editor_sync(Duration::from_millis(100));
        let wake = app.events.wake();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            let _ = wake.send(());
        });
        let started = std::time::Instant::now();
        assert!(matches!(app.wait_for_redraw().unwrap(), Redraw::Redraw));
        assert!(started.elapsed() >= Duration::from_millis(90));
    }

    #[test]
    fn input_redraw_skips_frame_budget() {
        let mut app = App::new(Buffer::from_string("a\n"), Flavor::Vim);
        app.last_frame = std::time::Instant::now() - FRAME_INTERVAL;
        app.events.push_input(Event::Key(key(KeyCode::Char('j'))));
        assert!(matches!(app.wait_for_redraw().unwrap(), Redraw::Redraw));
        app.last_frame = std::time::Instant::now();
        app.events.push_input(Event::Key(key(KeyCode::Char('i'))));
        let started = std::time::Instant::now();
        assert!(matches!(app.wait_for_redraw().unwrap(), Redraw::Redraw));
        assert!(started.elapsed() < FRAME_INTERVAL);
    }

    #[test]
    fn git_load_runs_on_a_worker() {
        let dir = crate::test_support::temp_dir("git_load_async");
        let path = dir.join("a.txt");
        std::fs::write(&path, "alpha\n").expect("write");
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["init", "-q"])
            .status()
            .expect("git init");
        let mut app = App::new(
            Buffer::from_file(path.to_str().expect("path")).expect("buffer"),
            Flavor::Vim,
        );
        app.sync_git();
        assert!(app.git_loading);
        assert!(app.git.is_none());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline && app.git.is_none() {
            app.poll_git_load();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.git.is_some());
        assert!(!app.git_loading);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn drag_selects_from_press_point() {
        let mut app = App::new(Buffer::from_string("abcdef\nghijkl"), Flavor::Vim);
        app.handle_mouse(press(5, 0)).expect("press");
        app.handle_mouse(drag(8, 1)).expect("drag");
        assert_eq!(app.editor_mode(), Mode::Visual);
        assert_eq!(app.editor_selection(), Some(((0, 0), (1, 3))));
    }

    #[test]
    fn dragging_below_the_buffer_stays_on_the_last_line() {
        let mut app = App::new(Buffer::from_string("abc\ndef"), Flavor::Vim);
        app.handle_mouse(press(0, 0)).expect("press");
        app.handle_mouse(drag(0, 10)).expect("drag");
        assert_eq!(app.cursor_position(), (1, 0));
    }

    #[test]
    fn paste_event_inserts_text_in_normal_mode() {
        let mut app = App::new(Buffer::from_string("ab\ncd\n"), Flavor::Vim);
        app.handle_paste("x".to_string()).expect("paste");
        assert_eq!(app.editor.visible_lines(0, 2), vec!["axb", "cd"]);
        assert!(event_needs_redraw(&Event::Paste("x".to_string())));
    }

    #[test]
    fn paste_event_fills_command_line() {
        let mut app = App::new(Buffer::from_string("ab\ncd\n"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char(':'))).expect("command");
        app.handle_paste("e other\nignored".to_string())
            .expect("paste");
        assert_eq!(app.editor.command_text(), "e other");
    }

    #[test]
    fn ctrl_d_scrolls_half_page() {
        let text = (1..=100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(Buffer::from_string(&text), Flavor::Vim);
        app.handle_resize(80, 22).expect("resize");
        for key in [
            key(KeyCode::Char('5')),
            key(KeyCode::Char('0')),
            key(KeyCode::Char('G')),
        ] {
            app.handle_key(key).expect("goto");
        }
        assert_eq!(app.cursor_position(), (49, 0));
        assert_eq!(app.viewport_top(), 40);
        app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL))
            .expect("scroll");
        assert_eq!(app.cursor_position(), (59, 0));
        assert_eq!(app.viewport_top(), 50);
    }

    #[test]
    fn zz_centers_cursor() {
        let text = (1..=100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(Buffer::from_string(&text), Flavor::Vim);
        app.handle_resize(80, 22).expect("resize");
        for key in [
            key(KeyCode::Char('5')),
            key(KeyCode::Char('0')),
            key(KeyCode::Char('G')),
        ] {
            app.handle_key(key).expect("goto");
        }
        app.handle_key(key(KeyCode::Char('z'))).expect("arm");
        app.handle_key(key(KeyCode::Char('z'))).expect("center");
        assert_eq!(app.cursor_position(), (49, 0));
        assert_eq!(app.viewport_top(), 40);
        app.handle_key(key(KeyCode::Char('H'))).expect("top");
        assert_eq!(app.cursor_position(), (40, 0));
    }

    #[test]
    fn vim_visual_c_enters_insert() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('c'))).expect("change");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.editor_selection(), None);
        app.handle_key(key(KeyCode::Char('X'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("escape");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_capital_c_enters_insert() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('C'))).expect("change");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_visual_line_capital_c_enters_insert() {
        let mut app = App::new(Buffer::from_string("abc\ndef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('V'))).expect("linewise");
        app.handle_key(key(KeyCode::Char('C'))).expect("change");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_visual_capital_s_enters_insert() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('S'))).expect("substitute");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_visual_line_capital_s_enters_insert() {
        let mut app = App::new(Buffer::from_string("abc\ndef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('V'))).expect("linewise");
        app.handle_key(key(KeyCode::Char('S'))).expect("substitute");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_visual_line_toggle() {
        let mut app = App::new(Buffer::from_string("a\nb\nc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('V'))).expect("linewise");
        assert_eq!(app.editor_mode(), Mode::VisualLine);
        app.handle_key(key(KeyCode::Char('j'))).expect("extend");
        app.handle_key(key(KeyCode::Char('V'))).expect("exit");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_visual_capital_d_deletes_lines() {
        let mut app = App::new(Buffer::from_string("aBcDeF"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('D'))).expect("delete");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_tilde_toggles() {
        let mut app = App::new(Buffer::from_string("aBcDeF"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('~'))).expect("toggle");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_tilde_w_toggles_word() {
        let mut app = App::new(Buffer::from_string("foo BAR baz"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('~'))).expect("tilde");
        app.handle_key(key(KeyCode::Char('w'))).expect("word");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_lower_line_toggles_line() {
        let mut app = App::new(Buffer::from_string("foo BAR"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('u'))).expect("lower");
        app.handle_key(key(KeyCode::Char('u'))).expect("line");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_goto_last_line() {
        let mut app = App::new(Buffer::from_string("abcdef\ngh"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('l'))).expect("move");
        app.handle_key(key(KeyCode::Char('l'))).expect("move");
        app.handle_key(key(KeyCode::Char('G'))).expect("goto");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (1, 1));
    }

    #[test]
    fn vim_normal_goto_first_line() {
        let mut app = App::new(Buffer::from_string("ab\ncd\nef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_goto_extends() {
        let mut app = App::new(Buffer::from_string("ab\ncd\nef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('G'))).expect("goto");
        assert_eq!(app.editor_mode(), Mode::Visual);
        assert_eq!(app.editor_selection(), Some(((0, 0), (2, 0))));
        assert_eq!(app.cursor_position(), (2, 0));
    }

    #[test]
    fn vim_normal_delete_to_last_line() {
        let mut app = App::new(Buffer::from_string("a\nbb\ncc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        app.handle_key(key(KeyCode::Char('G'))).expect("goto");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_delete_to_end_then_j_leaves_no_selection() {
        let mut app = App::new(Buffer::from_string("a\nbb\ncc\ndd"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        app.handle_key(key(KeyCode::Char('G'))).expect("goto");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_dgg_from_last() {
        let mut app = App::new(Buffer::from_string("a\nbb\ncc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_gv_reselects() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('v'))).expect("exit");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('v'))).expect("reselect");
        assert_eq!(app.editor_mode(), Mode::Visual);
        assert_eq!(app.editor_selection(), Some(((0, 0), (0, 2))));
        assert_eq!(app.cursor_position(), (0, 2));
    }

    #[test]
    fn vim_visual_gv_exchanges() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('v'))).expect("exit");
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('h'))).expect("shrink");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('v'))).expect("exchange");
        assert_eq!(app.editor_mode(), Mode::Visual);
        assert_eq!(app.editor_selection(), Some(((0, 0), (0, 2))));
        assert_eq!(app.cursor_position(), (0, 2));
    }

    #[test]
    fn vim_normal_gi_resumes_insert() {
        let mut app = App::new(Buffer::from_string("ab"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('i'))).expect("insert");
        app.handle_key(key(KeyCode::Char('X'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("escape");
        app.handle_key(key(KeyCode::Char('h'))).expect("move");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('i'))).expect("resume");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.cursor_position(), (0, 1));
        app.handle_key(key(KeyCode::Char('Z'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("escape");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 1));
    }

    #[test]
    fn vim_normal_shift_right() {
        let mut app = App::new(Buffer::from_string("foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('>'))).expect("shift");
        app.handle_key(key(KeyCode::Char('>'))).expect("shift");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_shift_right_exits() {
        let mut app = App::new(Buffer::from_string("ab\ncd"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('j'))).expect("extend");
        app.handle_key(key(KeyCode::Char('>'))).expect("shift");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_reindent_exits() {
        let mut app = App::new(Buffer::from_string("    a\n    b"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('V'))).expect("linewise");
        app.handle_key(key(KeyCode::Char('j'))).expect("extend");
        app.handle_key(key(KeyCode::Char('='))).expect("reindent");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_shift_word() {
        let mut app = App::new(Buffer::from_string("foo BAR"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('>'))).expect("shift");
        app.handle_key(key(KeyCode::Char('w'))).expect("word");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_normal_shift_find() {
        let mut app = App::new(Buffer::from_string("axbxc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('>'))).expect("shift");
        app.handle_key(key(KeyCode::Char('f'))).expect("find");
        app.handle_key(key(KeyCode::Char('x'))).expect("target");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_dot_repeats_delete() {
        let mut app = App::new(Buffer::from_string("a\nb\nc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        app.handle_key(key(KeyCode::Char('d'))).expect("line");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('.'))).expect("repeat");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_replace_tab_keeps_cursor_on_tab() {
        let mut app = App::new(Buffer::from_string("Hello world"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('r'))).expect("replace");
        app.handle_key(key(KeyCode::Tab)).expect("tab");
        let status = app.status_snapshot();
        assert_eq!(status.col, 0);
        assert_eq!(status.virtcol, 7);
        assert!(!status.line_empty);
    }

    #[test]
    fn changelist_walk_moves_through_changes() {
        let mut app = App::new(Buffer::from_string("aaa\nbbb\nccc\n"), Flavor::Vim);
        for k in ["x", "j", "x", "j", "x"] {
            app.handle_key(key(KeyCode::Char(k.chars().next().unwrap())))
                .expect("edit");
        }
        let mut positions = Vec::new();
        for _ in 0..3 {
            app.handle_key(key(KeyCode::Char('g'))).expect("g");
            app.handle_key(key(KeyCode::Char(';'))).expect("semicolon");
            positions.push(app.cursor_position());
        }
        assert_eq!(positions, vec![(2, 0), (1, 0), (0, 0)]);
    }

    #[test]
    fn status_reports_empty_line_position() {
        let mut app = App::new(Buffer::from_string("ab\n\ncd"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('j'))).expect("down");
        let status = app.status_snapshot();
        assert!(status.line_empty);
        assert_eq!(status.row, 1);
    }

    #[test]
    fn vim_dot_repeats_change_text() {
        let mut app = App::new(Buffer::from_string("aaa\nbbb"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('c'))).expect("change");
        app.handle_key(key(KeyCode::Char('c'))).expect("line");
        app.handle_key(key(KeyCode::Char('X'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("escape");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('.'))).expect("repeat");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (1, 0));
    }

    #[test]
    fn vim_normal_ge_moves() {
        let mut app = App::new(Buffer::from_string("foo BAR baz"), Flavor::Vim);
        for _ in 0..7 {
            app.handle_key(key(KeyCode::Char('l'))).expect("move");
        }
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('e'))).expect("motion");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 6));
    }

    #[test]
    fn vim_normal_dge_deletes() {
        let mut app = App::new(Buffer::from_string("foo BAR baz"), Flavor::Vim);
        for _ in 0..7 {
            app.handle_key(key(KeyCode::Char('l'))).expect("move");
        }
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('e'))).expect("motion");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 6));
    }

    #[test]
    fn vim_normal_tilde_toggles_and_advances() {
        let mut app = App::new(Buffer::from_string("aBc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('l'))).expect("move");
        app.handle_key(key(KeyCode::Char('~'))).expect("toggle");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 2));
    }

    #[test]
    fn vim_normal_goto_column_start_inserts() {
        let mut app = App::new(Buffer::from_string("abc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('l'))).expect("move");
        app.handle_key(key(KeyCode::Char('g'))).expect("g");
        app.handle_key(key(KeyCode::Char('I'))).expect("insert");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.cursor_position(), (0, 0));
        app.handle_key(key(KeyCode::Char('X'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("escape");
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn vim_visual_o_swaps_ends() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('o'))).expect("swap");
        assert_eq!(app.editor_mode(), Mode::Visual);
        assert_eq!(app.cursor_position(), (0, 0));
        assert_eq!(app.editor_selection(), Some(((0, 0), (0, 2))));
    }

    #[test]
    fn press_after_drag_leaves_visual() {
        let mut app = App::new(Buffer::from_string("abcdef\nghijkl"), Flavor::Vim);
        app.handle_mouse(press(5, 0)).expect("press");
        app.handle_mouse(drag(8, 1)).expect("drag");
        app.handle_mouse(press(0, 0)).expect("second press");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn wheel_down_scrolls_and_drags_cursor() {
        let mut app = App::new(Buffer::from_string(&"line\n".repeat(30)), Flavor::Vim);
        app.handle_mouse(wheel_down()).expect("wheel");
        assert_eq!(app.viewport_top(), 3);
        assert_eq!(app.cursor_position(), (3, 0));
    }

    #[test]
    fn wheel_right_scrolls_horizontally() {
        let mut app = App::new(Buffer::from_string(&"0123456789".repeat(8)), Flavor::Vim);
        app.handle_mouse(wheel_right()).expect("wheel");
        assert_eq!(app.editor.view_leftcol(), 6);
        assert_eq!(app.cursor_position(), (0, 6));
    }

    #[test]
    fn wheel_right_page_uses_window_width() {
        let mut app = App::new(Buffer::from_string(&"0123456789".repeat(8)), Flavor::Vim);
        app.handle_mouse(wheel_right_page()).expect("wheel");
        assert!(app.editor.view_leftcol() > 6);
        assert_eq!(app.cursor_position(), (0, app.editor.view_leftcol()));
    }

    #[test]
    fn wheel_keeps_visible_cursor() {
        let mut app = App::new(Buffer::from_string(&"line\n".repeat(30)), Flavor::Vim);
        app.handle_mouse(press(0, 10)).expect("press");
        app.handle_mouse(wheel_down()).expect("wheel");
        assert_eq!(app.viewport_top(), 3);
        assert_eq!(app.cursor_position(), (10, 0));
    }

    #[test]
    fn vim_delete_leaves_visual() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('d'))).expect("delete");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn vim_yank_leaves_visual() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('v'))).expect("visual");
        app.handle_key(key(KeyCode::Char('l'))).expect("extend");
        app.handle_key(key(KeyCode::Char('y'))).expect("yank");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.editor_selection(), None);
    }

    #[test]
    fn set_keymap_helix_falls_back_to_vim() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.run_command(set_command("keymap", "helix"))
            .expect("fallback");
        assert_eq!(app.flavor, Flavor::Vim);
        assert_eq!(
            app.last_message(),
            Some("Helix keymap was removed; using Vim")
        );
    }

    #[test]
    fn set_keymap_unknown_keeps_flavor() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.run_command(set_command("keymap", "personal"))
            .expect("unknown");
        assert_eq!(app.editor_mode(), Mode::Normal);
    }

    #[test]
    fn change_word_enters_insert() {
        let mut app = App::new(Buffer::from_string("foo bar"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('c'))).expect("pending");
        app.handle_key(key(KeyCode::Char('w'))).expect("change");
        assert_eq!(app.editor_mode(), Mode::Insert);
    }

    #[test]
    fn save_reports_lines_and_bytes() {
        let path = temp_path("msg_test.txt");
        let _ = std::fs::remove_file(&path);
        let mut buffer = Buffer::from_string("aa\nbb");
        buffer.path = Some(path.clone());
        let mut app = App::new(buffer, Flavor::Vim);
        app.handle_save(false).expect("save");
        let expected = format!("\"{path}\" [New] 2L, 6B written");
        assert_eq!(app.last_message(), Some(expected.as_str()));
        app.handle_save(false).expect("save again");
        let expected = format!("\"{path}\" 2L, 6B written");
        assert_eq!(app.last_message(), Some(expected.as_str()));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_without_path_reports_error() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.handle_save(false).expect("stays");
        assert_eq!(app.last_message(), Some("E32: No file name"));
    }

    #[test]
    fn save_readonly_file_reports_e45() {
        let target = temp_file("readonly_save.txt", "old\n");
        set_mode(&target, 0o444);
        let mut buffer = Buffer::from_string("new");
        buffer.path = Some(target.clone());
        let mut app = App::new(buffer, Flavor::Vim);
        app.handle_save(false).expect("stays");
        assert_eq!(
            app.last_message(),
            Some("E45: 'readonly' option is set (add ! to override)")
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old\n");
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn forced_save_overwrites_readonly_file() {
        let target = temp_file("readonly_force.txt", "old\n");
        set_mode(&target, 0o444);
        let mut buffer = Buffer::from_string("new");
        buffer.path = Some(target.clone());
        let mut app = App::new(buffer, Flavor::Vim);
        app.handle_save(true).expect("forced save");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new\n");
        assert_eq!(mode_of(&target), 0o444);
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn undo_without_history_reports() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.handle_undo().expect("undo");
        assert_eq!(app.last_message(), Some("Already at oldest change"));
    }

    #[test]
    fn redo_without_future_reports() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.handle_redo().expect("redo");
        assert_eq!(app.last_message(), Some("Already at newest change"));
    }

    #[test]
    fn undo_count_undoes_multiple_changes() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::PushCount(3));
        app.handle_undo().expect("undo");
        assert_eq!(app.editor.text_lines(), vec!["abcdef"]);
    }

    #[test]
    fn redo_count_redoes_multiple_changes() {
        let mut app = App::new(Buffer::from_string("abcdef"), Flavor::Vim);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::DeleteForward);
        app.editor.apply(Action::PushCount(3));
        app.handle_undo().expect("undo");
        app.editor.apply(Action::PushCount(3));
        app.handle_redo().expect("redo");
        assert_eq!(app.editor.text_lines(), vec!["def"]);
    }

    #[test]
    fn undo_after_insert_move_keeps_earlier_text() {
        let mut app = App::new(Buffer::from_string("base"), Flavor::Vim);
        app.editor.apply(Action::EnterInsert);
        app.editor.apply(Action::InsertChar('a'));
        app.editor.apply(Action::InsertChar('b'));
        app.editor.apply(Action::MoveRight);
        app.editor.apply(Action::InsertChar('X'));
        app.editor.apply(Action::ExitInsert);
        app.handle_undo().expect("undo");
        assert_eq!(app.editor.text_lines(), vec!["abbase"]);
    }

    #[test]
    fn undo_append_clamps_cursor() {
        let mut app = App::new(Buffer::from_string("base"), Flavor::Vim);
        app.editor.apply(Action::AppendLineEnd);
        app.editor.apply(Action::InsertChar('X'));
        app.editor.apply(Action::ExitInsert);
        app.handle_undo().expect("undo");
        assert_eq!((app.editor.row(), app.editor.col()), (0, 3));
    }

    #[test]
    fn unknown_keymap_reports() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.run_command(set_command("keymap", "personal"))
            .expect("unknown");
        assert_eq!(app.last_message(), Some("K103: Unknown keymap: personal"));
    }

    #[test]
    fn written_report_formats_like_editor() {
        let outcome = kawi_editor::WriteOutcome {
            lines: 3,
            bytes: 12,
            created: false,
        };
        assert_eq!(
            written_report("notes.txt", outcome),
            "\"notes.txt\" 3L, 12B written"
        );
        let created = kawi_editor::WriteOutcome {
            lines: 0,
            bytes: 0,
            created: true,
        };
        assert_eq!(
            written_report("fresh.txt", created),
            "\"fresh.txt\" [New] 0L, 0B written"
        );
    }

    #[test]
    fn search_refreshes_wanted_column_for_vertical_moves() {
        let text = "\tello world\n01234567890123456789\nxabc tail";
        let mut app = App::new(kawi_buffer::Buffer::from_string(text), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        for ch in "abc".chars() {
            app.handle_key(key(KeyCode::Char(ch))).expect("type");
        }
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        assert_eq!(app.cursor_position(), (2, 1));
        app.handle_key(key(KeyCode::Char('k'))).expect("up");
        assert_eq!(app.cursor_position(), (1, 1));
    }

    #[test]
    fn search_prompt_types_and_confirms() {
        let mut app = App::new(Buffer::from_string("foo bar foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        assert_eq!(app.editor_mode(), Mode::Search);
        app.handle_key(key(KeyCode::Char('a'))).expect("type");
        app.handle_key(key(KeyCode::Char('r'))).expect("type");
        assert_eq!(app.cursor_position(), (0, 5));
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 5));
    }

    #[test]
    fn substitute_command_edits_and_reports() {
        let mut app = App::new(Buffer::from_string("foo foo foo\n"), Flavor::Vim);
        type_command(&mut app, "s/foo/X/g");
        assert_eq!(app.last_message(), Some("3 substitutions on 1 line"));
        assert_eq!(app.editor.visible_lines(0, 1), vec!["X X X"]);
        assert_eq!(app.editor_mode(), Mode::Normal);
    }

    #[test]
    fn substitute_command_reports_missing_pattern() {
        let mut app = App::new(Buffer::from_string("abc\n"), Flavor::Vim);
        type_command(&mut app, "s/zzz/X/");
        assert_eq!(app.last_message(), Some("E486: Pattern not found: zzz"));
        assert_eq!(app.editor.visible_lines(0, 1), vec!["abc"]);
    }

    #[test]
    fn substitute_command_uses_visual_range() {
        let mut app = App::new(Buffer::from_string("foo\nfoo\nfoo\n"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('V'))).expect("visual");
        app.handle_key(key(KeyCode::Char('j'))).expect("extend");
        app.handle_key(key(KeyCode::Char(':'))).expect("command");
        assert_eq!(app.editor_mode(), Mode::Command);
        for ch in "s/foo/X/g".chars() {
            app.handle_key(key(KeyCode::Char(ch))).expect("type");
        }
        app.handle_key(key(KeyCode::Enter)).expect("run");
        assert_eq!(app.editor.visible_lines(0, 3), vec!["X", "X", "foo"]);
    }

    fn type_command(app: &mut App, text: &str) {
        for ch in format!(":{text}").chars() {
            app.handle_key(key(KeyCode::Char(ch))).expect("type");
        }
        app.handle_key(key(KeyCode::Enter)).expect("run");
    }

    fn search_forward(app: &mut App, pattern: &str) {
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        for ch in pattern.chars() {
            app.handle_key(key(KeyCode::Char(ch))).expect("type");
        }
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
    }

    #[test]
    fn search_options_apply_to_prompt_searches() {
        let mut app = App::new(
            kawi_buffer::Buffer::from_string("foo FOO Foo foo"),
            Flavor::Vim,
        );
        search_forward(&mut app, "foo");
        assert_eq!(app.cursor_position(), (0, 12));
        type_command(&mut app, "set ignorecase");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        app.handle_key(key(KeyCode::Char('0'))).expect("start");
        search_forward(&mut app, "foo");
        assert_eq!(app.cursor_position(), (0, 4));
        type_command(&mut app, "set smartcase");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        app.handle_key(key(KeyCode::Char('g'))).expect("goto");
        app.handle_key(key(KeyCode::Char('0'))).expect("start");
        search_forward(&mut app, "Foo");
        assert_eq!(app.cursor_position(), (0, 8));
    }

    #[test]
    fn star_searches_word_under_cursor() {
        let mut app = App::new(
            kawi_buffer::Buffer::from_string("foo FOO Foo foo"),
            Flavor::Vim,
        );
        type_command(&mut app, "set ignorecase");
        app.handle_key(key(KeyCode::Char('*'))).expect("star");
        assert_eq!(app.cursor_position(), (0, 4));
    }

    #[test]
    fn star_on_blank_line_reports_e348() {
        let mut app = App::new(kawi_buffer::Buffer::from_string(""), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('*'))).expect("star");
        assert_eq!(app.last_message(), Some("E348: No string under cursor"));
    }

    #[test]
    fn autoindent_command_toggles() {
        let mut app = App::new(kawi_buffer::Buffer::from_string("    abc"), Flavor::Vim);
        type_command(&mut app, "set noautoindent");
        app.handle_key(key(KeyCode::Char('A'))).expect("append");
        app.handle_key(key(KeyCode::Enter)).expect("enter");
        app.handle_key(key(KeyCode::Esc)).expect("esc");
        let lines = app.editor.visible_lines(0, app.editor.line_count() + 1);
        assert_eq!(lines, vec!["    abc".to_string(), "".to_string()]);
    }

    fn temp_file(name: &str, text: &str) -> String {
        let path = temp_path(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn temp_path(name: &str) -> String {
        crate::test_support::temp_root()
            .join(format!("kawi_app_{name}"))
            .to_string_lossy()
            .into_owned()
    }

    fn set_mode(path: &str, bits: u32) {
        use std::os::unix::fs::PermissionsExt;
        let permissions = std::fs::Permissions::from_mode(bits);
        std::fs::set_permissions(path, permissions).unwrap();
    }

    fn mode_of(path: &str) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn write_as_command_names_unnamed_buffer() {
        let target = temp_path("write_as_named.txt");
        let _ = std::fs::remove_file(&target);
        let mut app = App::new(kawi_buffer::Buffer::from_string("abc"), Flavor::Vim);
        type_command(&mut app, &format!("w {target}"));
        assert_eq!(app.editor.filename(), target);
        assert_eq!(
            app.last_message(),
            Some(format!("\"{target}\" [New] 1L, 4B written").as_str())
        );
        assert!(!app.editor.is_dirty());
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn write_as_existing_target_reports_e13() {
        let alpha = temp_file("write_as_alpha.txt", "alpha\n");
        let exists = temp_file("write_as_exists.txt", "old\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, &format!("w {exists}"));
        assert_eq!(
            app.last_message(),
            Some("E13: File exists (add ! to override)")
        );
        type_command(&mut app, &format!("w! {exists}"));
        assert_eq!(std::fs::read_to_string(&exists).unwrap(), "alpha\n");
    }

    #[test]
    fn delete_buffer_command_works() {
        let alpha = temp_file("delete_alpha.txt", "alpha\n");
        let bravo = temp_file("delete_bravo.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, &format!("e {bravo}"));
        type_command(&mut app, &format!("bd {alpha}"));
        assert_eq!(app.editor.listed_buffer_count(), 1);
        type_command(&mut app, "bd");
        assert_eq!(app.editor.listed_buffer_count(), 1);
        assert_eq!(app.editor.filename(), "[No Name]");
    }

    #[test]
    fn delete_modified_buffer_reports_e89() {
        let alpha = temp_file("delete_mod.txt", "alpha\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, "bd");
        assert_eq!(
            app.last_message(),
            Some("E89: No write since last change for buffer 1 (add ! to override)")
        );
    }

    #[test]
    fn select_buffer_by_partial_name() {
        let alpha = temp_file("select_name_alpha.txt", "alpha\n");
        let bravo = temp_file("select_name_bravo.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, &format!("e {bravo}"));
        type_command(&mut app, "b name_alpha");
        assert_eq!(app.editor.filename(), alpha);
        type_command(&mut app, "b zzz");
        assert_eq!(app.last_message(), Some("E94: No matching buffer for zzz"));
    }

    #[test]
    fn marks_command_pages_listing() {
        let path = temp_file("marks_listing.txt", "  alpha\n    beta\nthird\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        app.handle_resize(60, 10).expect("resize");
        app.handle_key(key(KeyCode::Char('j'))).expect("move");
        app.handle_key(key(KeyCode::Char('m'))).expect("mark");
        app.handle_key(key(KeyCode::Char('a'))).expect("name");
        type_command(&mut app, "marks");
        let lines = app.pager_lines().expect("pager");
        assert_eq!(lines[0], "");
        assert_eq!(lines[1], "mark line  col file/text");
        assert!(lines[2].starts_with(" a      2    0"), "{:?}", lines);
    }

    #[test]
    fn unset_mark_reports_e20() {
        let mut app = App::new(Buffer::from_string("abc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('`'))).expect("prefix");
        app.handle_key(key(KeyCode::Char('z'))).expect("name");
        assert_eq!(app.last_message(), Some("E20: Mark not set"));
    }

    #[test]
    fn list_buffers_pages_when_rows_overflow() {
        let alpha = temp_file("pager_alpha_file.txt", "one\ntwo\n");
        let bravo = temp_file("pager_bravo_file.txt", "three\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_resize(40, 10).expect("resize");
        type_command(&mut app, &format!("e {bravo}"));
        type_command(&mut app, "ls");
        assert!(app.pager_lines().is_some());
        app.handle_key(key(KeyCode::Enter)).expect("dismiss");
        assert!(app.pager_lines().is_none());
    }

    #[test]
    fn pager_replays_non_dismiss_keys() {
        let alpha = temp_file("pager_replay.txt", "one\ntwo\nthree\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_resize(40, 10).expect("resize");
        type_command(&mut app, "ls");
        assert!(app.pager_lines().is_some());
        app.handle_key(key(KeyCode::Char('j'))).expect("replay");
        assert!(app.pager_lines().is_none());
        assert_eq!(app.cursor_position(), (1, 0));
    }

    #[test]
    fn edit_command_switches_files() {
        let alpha = temp_file("edit_alpha.txt", "alpha\n");
        let bravo = temp_file("edit_bravo.txt", "bravo\ncharlie\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, &format!("e {bravo}"));
        assert_eq!(app.editor.filename(), bravo);
        assert_eq!(app.editor.line_count(), 2);
        type_command(&mut app, "e #");
        assert_eq!(app.editor.filename(), alpha);
    }

    #[test]
    fn edit_reload_reports_e37_when_dirty() {
        let alpha = temp_file("edit_dirty.txt", "alpha\n");
        let bravo = temp_file("edit_dirty_other.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, &format!("e {bravo}"));
        assert_eq!(app.editor.filename(), bravo);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, &format!("e {bravo}"));
        assert_eq!(
            app.last_message(),
            Some("E37: No write since last change (add ! to override)")
        );
        assert_eq!(app.editor.filename(), bravo);
        type_command(&mut app, "e!");
        assert_eq!(app.editor.filename(), bravo);
        assert!(!app.editor.is_dirty());
    }

    #[test]
    fn quit_dirty_buffer_reports_e37() {
        let alpha = temp_file("quit_dirty.txt", "alpha\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, "q");
        assert_eq!(app.last_message(), Some("E37: No write since last change"));
        type_command(&mut app, "q!");
        assert_eq!(app.last_message(), Some("E37: No write since last change"));
    }

    #[test]
    fn quit_reports_hidden_changes() {
        let alpha = temp_file("quit_hidden.txt", "alpha\n");
        let bravo = temp_file("quit_hidden_other.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, &format!("e {bravo}"));
        type_command(&mut app, "q");
        assert_eq!(app.last_message(), Some("E37: No write since last change"));
    }

    #[test]
    fn quit_all_reports_hidden_changes() {
        let alpha = temp_file("quit_all.txt", "alpha\n");
        let bravo = temp_file("quit_all_other.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('x'))).expect("delete");
        type_command(&mut app, &format!("e {bravo}"));
        type_command(&mut app, "qa");
        assert_eq!(app.last_message(), Some("E37: No write since last change"));
    }

    #[test]
    fn write_unnamed_buffer_reports_e32() {
        let mut app = App::new(kawi_buffer::Buffer::from_string("abc"), Flavor::Vim);
        type_command(&mut app, "w");
        assert_eq!(app.last_message(), Some("E32: No file name"));
    }

    #[test]
    fn list_buffers_shows_flags() {
        let alpha = temp_file("list_buffers.txt", "alpha\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, "ls");
        let message = app.last_message().unwrap();
        assert!(message.contains("  1 %a"));
        assert!(message.contains(&format!("\"{alpha}\"")));
        assert!(message.contains("line 1"));
    }

    #[test]
    fn alternate_key_switches_buffers() {
        let alpha = temp_file("alt_alpha.txt", "alpha\n");
        let bravo = temp_file("alt_bravo.txt", "bravo\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, &format!("e {bravo}"));
        app.handle_key(KeyEvent::new(KeyCode::Char('6'), KeyModifiers::CONTROL))
            .expect("alternate");
        assert_eq!(app.editor.filename(), alpha);
    }

    #[test]
    fn select_buffer_missing_reports_e86() {
        let alpha = temp_file("select_missing.txt", "alpha\n");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&alpha).unwrap(), Flavor::Vim);
        type_command(&mut app, "b 9");
        assert_eq!(app.last_message(), Some("E86: Buffer 9 does not exist"));
        type_command(&mut app, "b nope");
        assert_eq!(app.last_message(), Some("E94: No matching buffer for nope"));
    }

    #[test]
    fn numbers_show_by_default() {
        let app = App::new(Buffer::from_string("abc\ndef\nghi"), Flavor::Vim);
        assert!(app.editor.number());
        assert_eq!(app.editor.gutter_width(), 5);
        assert_eq!(
            app.editor.gutter_lines(0, 3),
            vec![
                "   1 ".to_string(),
                "   2 ".to_string(),
                "   3 ".to_string()
            ]
        );
    }

    #[test]
    fn set_number_command_shows_gutter() {
        let mut app = App::new(Buffer::from_string("abc\ndef\nghi"), Flavor::Vim);
        type_command(&mut app, "set nonumber");
        assert_eq!(app.editor.gutter_width(), 1);
        type_command(&mut app, "set number");
        assert_eq!(app.editor.gutter_width(), 5);
        assert_eq!(
            app.editor.gutter_lines(0, 3),
            vec![
                "   1 ".to_string(),
                "   2 ".to_string(),
                "   3 ".to_string()
            ]
        );
        assert_eq!(app.editor.cursor_wcol(), 5);
    }

    #[test]
    fn set_relativenumber_command_marks_cursor_line() {
        let mut app = App::new(Buffer::from_string("abc\ndef\nghi"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('j'))).expect("down");
        type_command(&mut app, "set relativenumber");
        assert!(app.editor.number());
        assert_eq!(
            app.editor.gutter_lines(0, 3),
            vec![
                "   1 ".to_string(),
                " 2   ".to_string(),
                "   1 ".to_string()
            ]
        );
    }

    #[test]
    fn set_numberwidth_command_validates() {
        let mut app = App::new(Buffer::from_string("abc"), Flavor::Vim);
        type_command(&mut app, "set numberwidth=0");
        assert_eq!(
            app.last_message(),
            Some("E487: Argument must be positive: numberwidth=0")
        );
        assert_eq!(app.editor.numberwidth(), 4);
        type_command(&mut app, "set numberwidth=21");
        assert_eq!(
            app.last_message(),
            Some("E474: Invalid argument: numberwidth=21")
        );
        type_command(&mut app, "set numberwidth=2");
        assert_eq!(app.editor.numberwidth(), 2);
    }

    #[test]
    fn click_maps_through_gutter_and_tab() {
        let mut app = App::new(Buffer::from_string("\tello world"), Flavor::Vim);
        type_command(&mut app, "set number");
        app.handle_mouse(press(3, 0)).expect("click gutter");
        assert_eq!(app.cursor_position(), (0, 0));
        app.handle_mouse(press(13, 0)).expect("click past tab");
        assert_eq!(app.cursor_position(), (0, 1));
        app.handle_mouse(press(4, 0)).expect("click tab start");
        assert_eq!(app.cursor_position(), (0, 0));
    }

    #[test]
    fn click_past_line_end_places_insert_caret_after_last_char() {
        let mut app = App::new(Buffer::from_string("abc"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('i'))).expect("insert");
        app.handle_mouse(press(30, 0)).expect("click past end");
        assert_eq!(app.editor_mode(), Mode::Insert);
        assert_eq!(app.cursor_position(), (0, 3));
        app.handle_key(key(KeyCode::Char('x'))).expect("type");
        assert_eq!(app.editor.visible_lines(0, 1), vec!["abcx"]);
    }

    #[test]
    fn click_past_line_end_keeps_normal_caret_on_last_char() {
        let mut app = App::new(Buffer::from_string("abc"), Flavor::Vim);
        app.handle_mouse(press(30, 0)).expect("click past end");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 2));
    }

    #[test]
    fn search_cancel_restores_origin() {
        let mut app = App::new(Buffer::from_string("foo bar foo"), Flavor::Vim);
        for _ in 0..4 {
            app.handle_key(key(KeyCode::Char('l'))).expect("move");
        }
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('a'))).expect("type");
        app.handle_key(key(KeyCode::Char('r'))).expect("type");
        app.handle_key(key(KeyCode::Esc)).expect("cancel");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 4));
    }

    #[test]
    fn event_needs_redraw_only_for_screen_events() {
        assert!(event_needs_redraw(&Event::Key(key(KeyCode::Char('j')))));
        assert!(event_needs_redraw(&Event::Resize(80, 24)));
        assert!(event_needs_redraw(&Event::FocusGained));
        assert!(event_needs_redraw(&Event::FocusLost));
        let moved = MouseEvent {
            kind: MouseEventKind::Moved,
            column: 3,
            row: 2,
            modifiers: KeyModifiers::NONE,
        };
        assert!(!event_needs_redraw(&Event::Mouse(moved)));
        let press = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 3,
            row: 2,
            modifiers: KeyModifiers::NONE,
        };
        assert!(event_needs_redraw(&Event::Mouse(press)));
    }

    #[test]
    fn search_next_reports_wrap() {
        let mut app = App::new(Buffer::from_string("ar ar ar"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('a'))).expect("type");
        app.handle_key(key(KeyCode::Char('r'))).expect("type");
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        assert_eq!(app.cursor_position(), (0, 3));
        app.handle_key(key(KeyCode::Char('n'))).expect("next");
        assert_eq!(app.cursor_position(), (0, 6));
        assert_eq!(app.last_message(), None);
        app.handle_key(key(KeyCode::Char('n'))).expect("wrap");
        assert_eq!(app.cursor_position(), (0, 0));
        assert_eq!(app.last_message(), None);
        assert_eq!(app.search_status_line().as_deref(), Some("W /ar [1/3]"));
    }

    #[test]
    fn search_without_pattern_reports() {
        let mut app = App::new(Buffer::from_string("foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('n'))).expect("next");
        assert_eq!(
            app.last_message(),
            Some("E35: No previous regular expression")
        );
    }

    #[test]
    fn search_no_match_reports() {
        let mut app = App::new(Buffer::from_string("foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('z'))).expect("type");
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        app.handle_key(key(KeyCode::Char('n'))).expect("next");
        assert_eq!(app.last_message(), Some("E486: Pattern not found: z"));
    }

    #[test]
    fn search_confirm_keeps_status_without_message() {
        let mut app = App::new(Buffer::from_string("foo bar foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('a'))).expect("type");
        app.handle_key(key(KeyCode::Char('r'))).expect("type");
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        assert_eq!(app.editor_mode(), Mode::Normal);
        assert_eq!(app.cursor_position(), (0, 5));
        assert_eq!(app.last_message(), None);
        assert_eq!(app.search_status_line().as_deref(), Some("/ar [1/1]"));
    }

    #[test]
    fn search_confirm_without_match_reports() {
        let mut app = App::new(Buffer::from_string("foo"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('z'))).expect("type");
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        assert_eq!(app.last_message(), Some("E486: Pattern not found: z"));
        assert_eq!(app.search_status_line(), None);
    }

    #[test]
    fn set_theme_switches_palette() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        assert_eq!(app.theme_name(), "default");
        app.run_command(set_command("theme", "gruvbox-dark"))
            .expect("switch");
        assert_eq!(app.theme_name(), "gruvbox-dark");
        assert_eq!(app.last_message(), None);
    }

    #[test]
    fn set_theme_unknown_reports_and_keeps() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.run_command(set_command("theme", "nope"))
            .expect("unknown");
        assert_eq!(app.theme_name(), "default");
        assert_eq!(app.last_message(), Some("K102: Unknown theme: nope"));
    }

    #[test]
    fn search_next_restores_status_after_wrap() {
        let mut app = App::new(Buffer::from_string("ar ar ar"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char('/'))).expect("search");
        app.handle_key(key(KeyCode::Char('a'))).expect("type");
        app.handle_key(key(KeyCode::Char('r'))).expect("type");
        app.handle_key(key(KeyCode::Enter)).expect("confirm");
        app.handle_key(key(KeyCode::Char('n'))).expect("next");
        assert_eq!(app.cursor_position(), (0, 6));
        app.handle_key(key(KeyCode::Char('n'))).expect("wrap");
        assert_eq!(app.last_message(), None);
        assert_eq!(app.search_status_line().as_deref(), Some("W /ar [1/3]"));
        app.handle_key(key(KeyCode::Char('n'))).expect("next");
        assert_eq!(app.last_message(), None);
        assert_eq!(app.cursor_position(), (0, 3));
        assert_eq!(app.search_status_line().as_deref(), Some("/ar [2/3]"));
    }

    #[test]
    fn command_prompts_feed_the_history() {
        let mut app = App::new(Buffer::from_string("hi"), Flavor::Vim);
        app.handle_key(key(KeyCode::Char(':'))).expect("colon");
        for character in "set nu".chars() {
            app.handle_key(key(KeyCode::Char(character))).expect("type");
        }
        app.handle_key(key(KeyCode::Enter)).expect("execute");
        app.handle_key(key(KeyCode::Char(':'))).expect("colon");
        for character in "aborted".chars() {
            app.handle_key(key(KeyCode::Char(character))).expect("type");
        }
        app.handle_key(key(KeyCode::Esc)).expect("cancel");
        assert_eq!(
            app.editor.history_entries().command,
            vec!["set nu", "aborted"]
        );
        app.handle_key(key(KeyCode::Char(':'))).expect("colon");
        app.handle_key(key(KeyCode::Up)).expect("up");
        assert_eq!(app.editor.command_text(), "aborted");
        app.handle_key(key(KeyCode::Up)).expect("up");
        assert_eq!(app.editor.command_text(), "set nu");
        app.handle_key(key(KeyCode::Esc)).expect("cancel");
    }

    #[test]
    fn missing_lsp_binary_reaches_the_status_line() {
        let root = std::env::temp_dir().join(format!("kawi_lsp_status_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("languages.toml");
        std::fs::write(
            &path,
            "[server.rust-analyzer]\ncommand = \"kawi-missing-rust-analyzer\"\n\n[[language]]\nname = \"rust\"\nlanguage_id = \"rust\"\nextensions = [\"rs\"]\nservers = [\"rust-analyzer\"]\n",
        )
        .unwrap();
        let mut buffer = Buffer::from_string("fn main() {}\n");
        buffer.path = Some("main.rs".to_string());
        let mut app = App::new(buffer, Flavor::Vim);
        app.lsp.load(&path, app.events.wake());
        app.sync_lsp();
        assert_eq!(
            app.lsp.status(),
            Some("lsp: rust-analyzer not found in PATH")
        );
        assert_eq!(
            app.status_snapshot().lsp,
            Some("lsp: rust-analyzer not found in PATH")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn syntax_results_reach_the_app() {
        let mut buffer = Buffer::from_string("// hi\nfn main() {}\n");
        buffer.path = Some("test.rs".to_string());
        let mut app = App::new(buffer, Flavor::Vim);
        app.refresh_syntax();
        wait_for_syntax(&mut app);
        assert!(app
            .syntax_spans
            .iter()
            .any(|span| kawi_syntax::registry().name(span.highlight) == Some("comment")));
    }

    #[test]
    fn syntax_coverage_avoids_scrolling_requests() {
        let text = (0..3_000)
            .map(|index| format!("fn function_{index}() {{}}\n"))
            .collect::<String>();
        let mut buffer = Buffer::from_string(&text);
        buffer.path = Some("large.rs".to_string());
        let mut app = App::new(buffer, Flavor::Vim);
        app.refresh_syntax();
        wait_for_syntax(&mut app);
        let generation = app.syntax_latest;
        let window = app.syntax_window.clone();
        let request = app.syntax_key.expect("request");
        assert!(window.start <= request.top);
        assert!(request.end <= window.end);
        assert!(window.end > 100);
        app.editor.apply(Action::ScrollHalfDown);
        app.refresh_syntax();
        assert_eq!(app.syntax_latest, generation);
        assert_eq!(app.syntax_window, window);
    }

    fn wait_for_syntax(app: &mut App) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            app.apply_syntax_results();
            if !app.syntax_spans.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("syntax result timed out");
    }

    #[test]
    fn unnamed_buffers_do_not_start_syntax() {
        let mut app = App::new(Buffer::from_string("plain\n"), Flavor::Vim);
        app.refresh_syntax();
        assert!(app.syntax.is_none());
        assert!(app.syntax_spans.is_empty());
    }

    fn wait_for_picker(app: &mut App) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            app.refresh_picker();
            if app
                .picker
                .as_ref()
                .is_some_and(|session| !session.picker().rows().is_empty())
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("picker result timed out");
    }

    fn picker_project(name: &str) -> String {
        let root = std::env::temp_dir().join(format!("kawi_picker_app_{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("alpha.txt"), "needle one\n").unwrap();
        std::fs::write(root.join("beta.txt"), "needle two\n").unwrap();
        root.join("alpha.txt").to_string_lossy().into_owned()
    }

    #[test]
    fn pick_files_command_opens_selected_file() {
        let path = picker_project("files");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        type_command(&mut app, "pick files");
        assert!(app.picker.is_some());
        wait_for_picker(&mut app);
        app.handle_key(key(KeyCode::Char('b'))).expect("filter");
        app.handle_key(key(KeyCode::Char('e'))).expect("filter");
        app.handle_key(key(KeyCode::Char('t'))).expect("filter");
        app.handle_key(key(KeyCode::Enter)).expect("open");
        assert!(app.editor.filename().ends_with("beta.txt"));
    }

    #[test]
    fn pick_grep_command_opens_match_position() {
        let path = picker_project("grep");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        type_command(&mut app, "pick grep");
        for character in "needle".chars() {
            app.handle_key(key(KeyCode::Char(character)))
                .expect("query");
        }
        wait_for_picker(&mut app);
        app.handle_key(key(KeyCode::Enter)).expect("open");
        assert!(app.editor.filename().ends_with("alpha.txt"));
        assert_eq!((app.editor.row(), app.editor.col()), (0, 0));
    }

    #[test]
    fn replace_command_opens_the_replace_session() {
        let path = picker_project("replace_command");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        type_command(&mut app, "replace");
        assert!(app.picker.is_none());
        assert!(app.replace.is_some());
    }

    #[test]
    fn ctrl_r_converts_a_grep_picker_into_a_replace_session() {
        let path = picker_project("replace_ctrl_r");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        type_command(&mut app, "pick grep");
        for character in "needle".chars() {
            app.handle_key(key(KeyCode::Char(character)))
                .expect("query");
        }
        wait_for_picker(&mut app);
        app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL))
            .expect("replace");
        assert!(app.picker.is_none());
        let session = app.replace.as_ref().expect("replace session");
        assert_eq!(session.query(), "needle");
        assert_eq!(session.replacement(), "");
        assert_eq!(session.stage(), ReplaceStage::Replacement);
    }

    #[test]
    fn pick_buffers_command_selects_an_open_buffer() {
        let path = picker_project("buffers");
        let mut app = App::new(kawi_buffer::Buffer::from_file(&path).unwrap(), Flavor::Vim);
        let beta = Path::new(&path).with_file_name("beta.txt");
        type_command(&mut app, &format!("edit {}", beta.display()));
        type_command(&mut app, "pick buffers");
        assert!(app.picker.is_some());
        app.handle_key(key(KeyCode::Enter)).expect("open");
        assert!(app.editor.filename().ends_with("alpha.txt"));
    }
}
