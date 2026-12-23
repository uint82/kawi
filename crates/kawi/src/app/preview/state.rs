use super::loading::PreviewLoading;
use super::syntax::PreviewSyntax;
use super::view::PreviewView;
use super::worker::{PreviewFile, PreviewService};
use kawi_syntax::{LanguageId, SyntaxResult, SyntaxSpan};
use kawi_tui::display;
use kawi_tui::icons::{self, Icon};
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub(super) const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(80);

#[derive(Default)]
pub(crate) struct PreviewState {
    pub(super) service: Option<PreviewService>,
    syntax: PreviewSyntax,
    root: PathBuf,
    pub(super) target: Option<PreviewTarget>,
    pub(super) deadline: Option<Instant>,
    pub(super) request: Option<u64>,
    pub(super) entry: Option<PreviewEntry>,
    pub(super) view: PreviewView,
    tabstop: usize,
    pub(super) status: Option<String>,
    pub(super) loading: PreviewLoading,
}

pub(super) struct PreviewTarget {
    pub(super) path: PathBuf,
    pub(super) text: Option<Rope>,
    pub(super) focus_line: usize,
}

pub(super) struct PreviewEntry {
    pub(super) icon: Icon,
    pub(super) title: String,
    pub(super) lines: Vec<String>,
    pub(super) first_line: usize,
    pub(super) total_lines: usize,
    pub(super) focus_line: usize,
    pub(super) syntax: Vec<SyntaxSpan>,
}

impl PreviewState {
    pub(crate) fn new(root: PathBuf, wake: Sender<()>) -> Self {
        Self {
            service: Some(PreviewService::with_wake(wake.clone())),
            syntax: PreviewSyntax::new(wake),
            root,
            ..Self::default()
        }
    }

    pub(crate) fn detach(&mut self) {
        if let Some(service) = self.service.as_mut() {
            service.detach();
        }
        self.syntax.detach();
    }

    pub(crate) fn schedule(
        &mut self,
        path: &Path,
        text: Option<Rope>,
        focus_line: usize,
        now: Instant,
    ) {
        self.target = Some(PreviewTarget {
            path: path.to_path_buf(),
            text,
            focus_line,
        });
        self.deadline = Some(now.checked_add(PREVIEW_DEBOUNCE).unwrap_or(now));
        self.request = None;
        self.syntax.cancel();
        self.entry = None;
        self.view.reset_view();
        self.status = None;
        self.loading.schedule(now);
    }

    pub(crate) fn clear(&mut self) {
        self.target = None;
        self.deadline = None;
        self.request = None;
        self.syntax.cancel();
        self.entry = None;
        self.view.clear();
        self.status = None;
        self.loading.finish();
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
            .into_iter()
            .chain(self.loading.deadline())
            .min()
    }

    pub(crate) fn tick(&mut self, now: Instant) -> bool {
        let mut changed = self.loading.tick(now);
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            changed |= self.submit_pending();
        }
        changed
    }

    pub(crate) fn poll(&mut self, now: Instant) -> bool {
        let preview_changed = self.poll_preview(now);
        let syntax_changed = self.poll_syntax();
        preview_changed || syntax_changed
    }

    fn poll_preview(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while let Some(result) = self.service.as_ref().and_then(PreviewService::try_recv) {
            changed |= self.handle_preview_result(result, now);
        }
        changed
    }

    pub(super) fn apply_preview(&mut self, result: PreviewFile, now: Instant) {
        let Some(text) = result.text else {
            return;
        };
        let is_refill = self.entry.is_some();
        let target_changed = !self.syntax.matches(&result.path);
        let previous_syntax = self
            .entry
            .take()
            .map(|entry| entry.syntax)
            .unwrap_or_default();
        let loaded = result.first_line..result.first_line.saturating_add(result.lines.len());
        self.status = None;
        self.entry = Some(PreviewEntry {
            icon: icons::for_path(&result.path.to_string_lossy()),
            title: self.title_for(&result.path),
            lines: result.lines,
            first_line: result.first_line,
            total_lines: result.total_lines,
            focus_line: result.focus_line,
            syntax: if target_changed {
                Vec::new()
            } else {
                previous_syntax
            },
        });
        self.submit_syntax(&result.path, text, result.first_line, result.total_lines);
        self.sync_horizontal_bounds();
        if is_refill {
            if self.view.clamp_to_loaded(loaded, result.total_lines) {
                self.schedule_refill(now);
            }
        } else {
            self.view.center(result.focus_line, result.total_lines);
        }
    }

    fn submit_syntax(&mut self, path: &Path, text: Rope, first_line: usize, total_lines: usize) {
        let language = LanguageId::from_path(&path.to_string_lossy());
        let Some(entry) = self.entry.as_ref() else {
            self.loading.finish();
            return;
        };
        let end = first_line
            .saturating_add(entry.lines.len())
            .min(total_lines);
        let submitted = self.syntax.submit(path, language, text, first_line, end);
        if submitted.is_none() {
            self.loading.finish();
        }
    }

    fn poll_syntax(&mut self) -> bool {
        let mut changed = false;
        while let Some(result) = self.syntax.poll() {
            if self.apply_syntax(result) {
                changed = true;
            }
        }
        changed
    }

    fn apply_syntax(&mut self, result: SyntaxResult) -> bool {
        let Some(entry) = self.entry.as_mut() else {
            return false;
        };
        entry.syntax = result.spans;
        self.loading.finish();
        true
    }

    fn title_for(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    pub(crate) fn icon(&self) -> Option<Icon> {
        self.entry.as_ref().map(|entry| entry.icon)
    }

    pub(crate) fn title(&self) -> Option<&str> {
        if let Some(error) = self.status.as_deref() {
            return Some(error);
        }
        self.entry.as_ref().map(|entry| entry.title.as_str())
    }

    pub(crate) fn lines(&self) -> &[String] {
        self.entry
            .as_ref()
            .map_or(&[], |entry| entry.lines.as_slice())
    }

    pub(crate) fn first_line(&self) -> usize {
        self.entry.as_ref().map_or(0, |entry| entry.first_line)
    }

    pub(crate) fn total_lines(&self) -> usize {
        self.entry.as_ref().map_or(0, |entry| entry.total_lines)
    }

    pub(crate) fn focus_line(&self) -> Option<usize> {
        self.entry.as_ref().map(|entry| entry.focus_line)
    }

    pub(crate) fn syntax(&self) -> &[SyntaxSpan] {
        self.entry
            .as_ref()
            .map_or(&[], |entry| entry.syntax.as_slice())
    }

    pub(crate) fn set_view_height(&mut self, height: usize) {
        let was_hidden = self.view.height() == 0;
        let focus_line = self.entry.as_ref().map(|entry| entry.focus_line);
        let total_lines = self.total_lines();
        self.view.set_height(height, focus_line, total_lines);
        if was_hidden && height > 0 && total_lines > 0 {
            self.sync_horizontal_bounds();
        }
    }

    pub(crate) fn set_view_width(&mut self, width: usize, tabstop: usize) {
        self.tabstop = tabstop;
        self.view.set_width(width, self.max_left(width));
    }

    pub(crate) fn top_line(&self) -> usize {
        self.view.top()
    }

    pub(crate) fn left(&self) -> usize {
        self.view.left()
    }

    pub(crate) fn scroll_view(&mut self, delta: isize, now: Instant) {
        self.scroll_and_schedule_refill(delta, now);
    }

    pub(crate) fn scroll_horizontal(&mut self, delta: isize, page: bool) {
        self.view.scroll_horizontal(delta, page);
    }

    fn sync_horizontal_bounds(&mut self) {
        let width = self.view.width();
        self.view.set_width(width, self.max_left(width));
    }

    fn max_left(&self, width: usize) -> usize {
        if width == 0 {
            return 0;
        }
        let widest = self
            .lines()
            .iter()
            .map(|line| display::screen_len(line, self.tabstop))
            .max()
            .unwrap_or(0);
        widest.saturating_sub(width)
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.loading.is_visible()
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
