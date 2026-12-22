use super::state::{PreviewEntry, PreviewState, PREVIEW_DEBOUNCE};
use super::view::PreviewView;
use super::worker::{PreviewFile, PreviewPosition};
use std::time::Instant;

impl PreviewState {
    pub(super) fn submit_pending(&mut self) -> bool {
        let Some(target) = self.target.as_ref() else {
            return false;
        };
        let focus_line = target.focus_line;
        let anchor_line = self.request_anchor(focus_line);
        let path = target.path.clone();
        let text = target.text.clone();
        let Some(service) = self.service.as_ref() else {
            self.status = Some("preview unavailable".to_string());
            self.loading = false;
            return true;
        };
        self.request = Some(service.submit(
            path,
            text,
            PreviewPosition {
                focus_line,
                anchor_line,
            },
        ));
        self.loading = true;
        true
    }

    pub(super) fn handle_preview_result(&mut self, result: PreviewFile, now: Instant) -> bool {
        if Some(result.id) != self.request {
            return false;
        }
        self.request = None;
        if let Some(error) = result.error {
            self.status = Some(error);
            self.loading = false;
            return true;
        }
        if result.text.is_none() {
            return true;
        }
        self.apply_preview(result, now);
        true
    }

    pub(super) fn scroll_and_schedule_refill(&mut self, delta: isize, now: Instant) {
        let Some(entry) = self.entry.as_ref() else {
            return;
        };
        let loaded = entry.first_line..entry.first_line.saturating_add(entry.lines.len());
        self.view.scroll(delta, loaded, entry.total_lines);
        if near_loaded_edge(&self.view, entry) {
            self.schedule_refill(now);
        }
    }

    pub(super) fn schedule_refill(&mut self, now: Instant) {
        if self.deadline.is_some() || self.request.is_some() {
            return;
        }
        self.deadline = Some(now.checked_add(PREVIEW_DEBOUNCE).unwrap_or(now));
    }

    pub(super) fn request_anchor(&self, focus_line: usize) -> usize {
        let Some(entry) = self.entry.as_ref() else {
            return focus_line;
        };
        viewport_center(self.view.top(), self.view.height(), entry.total_lines)
    }
}

fn near_loaded_edge(view: &PreviewView, entry: &PreviewEntry) -> bool {
    if view.height() == 0 || entry.lines.is_empty() || entry.total_lines == 0 {
        return false;
    }
    let top = view.top();
    let height = view.height();
    let loaded_end = entry.first_line.saturating_add(entry.lines.len());
    let near_start = entry.first_line > 0 && top <= entry.first_line.saturating_add(height);
    let near_end = loaded_end < entry.total_lines
        && top.saturating_add(height).saturating_add(height) >= loaded_end;
    near_start || near_end
}

fn viewport_center(top: usize, height: usize, total_lines: usize) -> usize {
    top.saturating_add(height / 2)
        .min(total_lines.saturating_sub(1))
}
