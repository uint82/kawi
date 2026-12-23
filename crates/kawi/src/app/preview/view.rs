use std::ops::Range;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreviewView {
    top: usize,
    height: usize,
    left: usize,
    width: usize,
    max_left: usize,
}

impl PreviewView {
    pub(super) fn top(&self) -> usize {
        self.top
    }

    pub(super) fn height(&self) -> usize {
        self.height
    }

    pub(super) fn left(&self) -> usize {
        self.left
    }

    pub(super) fn width(&self) -> usize {
        self.width
    }

    pub(super) fn reset_top(&mut self) {
        self.top = 0;
    }

    pub(super) fn reset_horizontal(&mut self) {
        self.left = 0;
        self.max_left = 0;
    }

    pub(super) fn reset_view(&mut self) {
        self.reset_top();
        self.reset_horizontal();
    }

    pub(super) fn clear(&mut self) {
        self.reset_view();
        self.height = 0;
    }

    pub(super) fn set_width(&mut self, width: usize, max_left: usize) {
        self.width = width;
        if width == 0 || self.height == 0 {
            self.reset_horizontal();
            return;
        }
        self.max_left = max_left;
        self.left = self.left.min(max_left);
    }

    pub(super) fn scroll_horizontal(&mut self, delta: isize, page: bool) {
        if self.height == 0 || self.width == 0 || self.max_left == 0 || delta == 0 {
            return;
        }
        let columns = if page {
            self.width
        } else {
            delta.unsigned_abs()
        };
        self.left = if delta < 0 {
            self.left.saturating_sub(columns)
        } else {
            self.left.saturating_add(columns).min(self.max_left)
        };
    }

    pub(super) fn set_height(
        &mut self,
        height: usize,
        focus_line: Option<usize>,
        total_lines: usize,
    ) {
        let was_hidden = self.height == 0;
        self.height = height;
        if height == 0 || total_lines == 0 {
            self.reset_top();
            self.reset_horizontal();
            return;
        }
        if was_hidden {
            if let Some(focus_line) = focus_line {
                self.center(focus_line, total_lines);
            }
            return;
        }
        self.clamp(total_lines);
    }

    pub(super) fn center(&mut self, focus_line: usize, total_lines: usize) {
        if self.height == 0 || total_lines == 0 {
            self.reset_top();
            return;
        }
        let max_top = total_lines.saturating_sub(self.height);
        self.top = focus_line.saturating_sub(self.height / 2).min(max_top);
    }

    pub(super) fn scroll(&mut self, delta: isize, loaded: Range<usize>, total_lines: usize) {
        if self.height == 0 || total_lines == 0 || loaded.is_empty() {
            return;
        }
        let (min_top, max_top) = self.scroll_bounds(loaded, total_lines);
        let top = self.top.clamp(min_top, max_top);
        self.top = if delta < 0 {
            top.saturating_sub(delta.unsigned_abs()).max(min_top)
        } else {
            top.saturating_add(delta.unsigned_abs()).min(max_top)
        };
    }

    pub(super) fn clamp_to_loaded(&mut self, loaded: Range<usize>, total_lines: usize) -> bool {
        if self.height == 0 || total_lines == 0 {
            self.reset_top();
            return false;
        }
        let (min_top, max_top) = self.loaded_bounds(loaded, total_lines);
        let clamped = self.top.clamp(min_top, max_top);
        let changed = clamped != self.top;
        self.top = clamped;
        changed
    }

    fn clamp(&mut self, total_lines: usize) {
        self.top = self.top.min(total_lines.saturating_sub(self.height));
    }

    fn loaded_bounds(&self, loaded: Range<usize>, total_lines: usize) -> (usize, usize) {
        let file_max_top = total_lines.saturating_sub(self.height);
        let min_top = loaded.start.min(file_max_top);
        let max_top = loaded
            .end
            .saturating_sub(self.height)
            .min(file_max_top)
            .max(min_top);
        (min_top, max_top)
    }

    fn scroll_bounds(&self, loaded: Range<usize>, total_lines: usize) -> (usize, usize) {
        if loaded.len() >= self.height {
            self.loaded_bounds(loaded, total_lines)
        } else {
            (0, total_lines.saturating_sub(self.height))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible_view(height: usize, focus_line: usize, total_lines: usize) -> PreviewView {
        let mut view = PreviewView::default();
        view.set_height(height, Some(focus_line), total_lines);
        view
    }

    #[test]
    fn centers_the_focus_line_in_the_body() {
        let view = visible_view(20, 50, 100);
        assert_eq!(view.top(), 40);
    }

    #[test]
    fn centers_the_focus_line_using_half_the_body_height() {
        let view = visible_view(5, 50, 100);
        assert_eq!(view.top(), 48);
    }

    #[test]
    fn clamps_the_top_near_the_end_of_the_file() {
        let view = visible_view(20, 95, 100);
        assert_eq!(view.top(), 80);
    }

    #[test]
    fn keeps_a_short_file_at_the_top() {
        let view = visible_view(20, 5, 10);
        assert_eq!(view.top(), 0);
    }

    #[test]
    fn resets_the_top_when_the_preview_hides() {
        let mut view = visible_view(20, 50, 100);
        view.set_height(0, Some(50), 100);
        assert_eq!(view.top(), 0);
    }

    #[test]
    fn centers_the_focus_line_when_the_preview_becomes_visible() {
        let mut view = visible_view(20, 50, 100);
        view.set_height(0, Some(50), 100);
        view.set_height(20, Some(50), 100);
        assert_eq!(view.top(), 40);
    }

    #[test]
    fn clamps_the_top_when_the_preview_grows() {
        let mut view = visible_view(20, 50, 100);
        view.set_height(80, Some(50), 100);
        assert_eq!(view.top(), 20);
    }

    #[test]
    fn keeps_the_top_at_zero_without_content() {
        let mut view = visible_view(20, 50, 100);
        view.set_height(20, None, 0);
        assert_eq!(view.top(), 0);
    }

    #[test]
    fn clearing_the_view_resets_the_height_for_the_next_content() {
        let mut view = visible_view(20, 50, 100);
        view.clear();
        view.set_height(20, Some(50), 100);
        assert_eq!(view.top(), 40);
    }

    #[test]
    fn ignores_centering_while_the_preview_is_hidden() {
        let mut view = PreviewView::default();
        view.center(50, 100);
        assert_eq!(view.top(), 0);
    }

    #[test]
    fn scrolls_down_and_up_within_the_loaded_slice() {
        let mut view = visible_view(20, 50, 100);
        view.scroll(3, 0..100, 100);
        assert_eq!(view.top(), 43);
        view.scroll(-6, 0..100, 100);
        assert_eq!(view.top(), 37);
    }

    #[test]
    fn clamps_to_the_loaded_slice_when_it_is_narrower_than_the_file() {
        let mut view = visible_view(20, 50, 100);
        view.scroll(100, 30..70, 100);
        assert_eq!(view.top(), 50);
        view.scroll(-100, 30..70, 100);
        assert_eq!(view.top(), 30);
    }

    #[test]
    fn clamps_to_the_file_end_when_the_loaded_slice_is_shorter_than_the_body() {
        let mut view = visible_view(20, 50, 100);
        view.scroll(100, 80..90, 100);
        assert_eq!(view.top(), 80);
    }

    #[test]
    fn a_hidden_view_ignores_scrolling() {
        let mut view = PreviewView::default();
        view.scroll(3, 0..100, 100);
        assert_eq!(view.top(), 0);
    }

    #[test]
    fn clamping_to_a_loaded_slice_preserves_a_top_inside_it() {
        let mut view = visible_view(20, 50, 100);
        assert!(!view.clamp_to_loaded(30..70, 100));
        assert_eq!(view.top(), 40);
    }

    #[test]
    fn clamping_to_a_loaded_slice_moves_a_top_outside_it_to_the_edge() {
        let mut view = visible_view(20, 50, 100);
        assert!(view.clamp_to_loaded(60..80, 100));
        assert_eq!(view.top(), 60);
    }
}
