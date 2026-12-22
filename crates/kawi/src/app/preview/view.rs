#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreviewView {
    top: usize,
    height: usize,
}

impl PreviewView {
    pub(super) fn top(&self) -> usize {
        self.top
    }

    pub(super) fn reset_top(&mut self) {
        self.top = 0;
    }

    pub(super) fn clear(&mut self) {
        self.reset_top();
        self.height = 0;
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

    fn clamp(&mut self, total_lines: usize) {
        self.top = self.top.min(total_lines.saturating_sub(self.height));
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
}
