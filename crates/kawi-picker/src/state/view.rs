use super::Picker;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct PickerView {
    top: usize,
    height: usize,
    left: usize,
    width: usize,
    max_left: usize,
}

impl PickerView {
    pub(super) fn top(&self) -> usize {
        self.top
    }

    pub(super) fn left(&self) -> usize {
        self.left
    }

    pub(super) fn set_height(&mut self, height: usize) {
        self.height = height;
        if height == 0 {
            self.reset_horizontal();
        }
    }

    pub(super) fn set_width(&mut self, width: usize, max_left: usize) {
        self.width = width;
        if width == 0 || self.height == 0 {
            self.max_left = 0;
            self.left = 0;
            return;
        }
        self.max_left = max_left;
        self.left = self.left.min(max_left);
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

    pub(super) fn scroll_horizontal(&mut self, delta: isize, page: bool) {
        if self.width == 0 || self.max_left == 0 || delta == 0 {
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

    pub(super) fn reveal(&mut self, selected: Option<usize>, row_count: usize) {
        if self.height == 0 || row_count == 0 {
            self.top = 0;
            return;
        }
        let Some(index) = selected else {
            self.clamp_top(row_count);
            return;
        };
        if index < self.top {
            self.top = index;
        } else if index >= self.top.saturating_add(self.height) {
            self.top = index.saturating_add(1).saturating_sub(self.height);
        }
        self.clamp_top(row_count);
    }

    pub(super) fn scroll(&mut self, delta: isize, row_count: usize) {
        if self.height == 0 || row_count == 0 {
            self.top = 0;
            return;
        }
        let max_top = row_count.saturating_sub(self.height);
        let top = self.top.min(max_top);
        self.top = if delta < 0 {
            top.saturating_sub(delta.unsigned_abs())
        } else {
            top.saturating_add(delta.unsigned_abs()).min(max_top)
        };
    }

    pub(super) fn last_visible(&self, row_count: usize) -> Option<usize> {
        if self.height == 0 || row_count == 0 {
            return None;
        }
        Some(
            self.top
                .saturating_add(self.height)
                .saturating_sub(1)
                .min(row_count - 1),
        )
    }

    pub(super) fn row_index(&self, offset: usize, row_count: usize) -> Option<usize> {
        if self.height > 0 && offset >= self.height {
            return None;
        }
        let index = self.top.saturating_add(offset);
        (index < row_count).then_some(index)
    }

    fn clamp_top(&mut self, row_count: usize) {
        self.top = self.top.min(row_count.saturating_sub(self.height));
    }
}

impl Picker {
    pub fn view_top(&self) -> usize {
        self.view.top()
    }

    pub fn view_left(&self) -> usize {
        self.view.left()
    }

    pub fn set_view_height(&mut self, height: usize) {
        self.view.set_height(height);
        self.reveal_selection();
    }

    pub fn set_view_width(&mut self, width: usize, max_left: usize) {
        self.view.set_width(width, max_left);
    }

    pub fn scroll_view(&mut self, delta: isize) {
        self.view.scroll(delta, self.rows.len());
        self.clamp_selection_to_view();
    }

    pub fn scroll_view_horizontal(&mut self, delta: isize, page: bool) {
        self.view.scroll_horizontal(delta, page);
    }

    pub fn click_row(&mut self, offset: usize) -> bool {
        let Some(index) = self.view.row_index(offset, self.rows.len()) else {
            return false;
        };
        if self.selected == Some(index) {
            return false;
        }
        self.selected = Some(index);
        true
    }

    pub(super) fn reveal_selection(&mut self) {
        self.view.reveal(self.selected, self.rows.len());
    }

    pub(super) fn reset_view(&mut self) {
        self.view.reset_view();
    }

    fn clamp_selection_to_view(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        let Some(last) = self.view.last_visible(self.rows.len()) else {
            return;
        };
        self.selected = Some(selected.clamp(self.view.top(), last));
    }
}
