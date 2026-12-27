//! Selection and scroll state for the overlay rows.
//!
//! The host draws two border rows around the content, so the visible page is
//! the committed overlay height minus two. There is no resize event while an
//! overlay is open; recomputing on open and on selection is the contract.

pub const BORDER_ROWS: u32 = 2;

pub fn page_size(overlay_height: u32) -> usize {
    overlay_height.saturating_sub(BORDER_ROWS) as usize
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Viewport {
    selected: Option<usize>,
    scroll: usize,
}

impl Viewport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn clear(&mut self) {
        self.selected = None;
        self.scroll = 0;
    }

    /// Keep selection and scroll inside the current row range. A zero-height
    /// page is treated as one row during clamping so selection still moves;
    /// the host border guarantees at least one content row in practice.
    pub fn clamp(&mut self, row_count: usize, page: usize) {
        if row_count == 0 {
            self.clear();
            return;
        }
        let page = page.max(1);
        let selected = self.selected.unwrap_or(0).min(row_count - 1);
        self.selected = Some(selected);
        if self.scroll > selected {
            self.scroll = selected;
        } else if selected >= self.scroll.saturating_add(page) {
            self.scroll = selected + 1 - page;
        }
        self.scroll = self.scroll.min(row_count.saturating_sub(page));
    }

    /// Move the selected row by signed rows and clamp at both ends. Moving
    /// from an empty selection starts at row zero.
    pub fn move_by(&mut self, delta: isize, row_count: usize, page: usize) {
        if row_count == 0 {
            self.clear();
            return;
        }
        let selected = self.selected.unwrap_or(0);
        let moved = if delta < 0 {
            selected.saturating_sub(delta.unsigned_abs())
        } else {
            selected.saturating_add(delta as usize)
        };
        self.selected = Some(moved.min(row_count - 1));
        self.clamp(row_count, page);
    }
}

#[cfg(test)]
mod tests {
    use super::{page_size, Viewport};

    fn assert_visible(viewport: Viewport, rows: usize, page: usize) {
        let selected = viewport.selected().unwrap();
        assert!(selected < rows);
        assert!(viewport.scroll() <= selected);
        assert!(selected < viewport.scroll() + page);
        assert!(viewport.scroll() <= rows.saturating_sub(page));
    }

    #[test]
    fn page_size_subtracts_the_two_host_border_rows() {
        assert_eq!(page_size(12), 10);
        assert_eq!(page_size(3), 1);
        assert_eq!(page_size(0), 0);
    }

    #[test]
    fn selection_clamps_at_both_ends() {
        let mut viewport = Viewport::new();
        viewport.move_by(-1, 20, 5);
        assert_eq!(viewport.selected(), Some(0));
        viewport.move_by(100, 20, 5);
        assert_eq!(viewport.selected(), Some(19));
        viewport.move_by(-100, 20, 5);
        assert_eq!(viewport.selected(), Some(0));
        assert_eq!(viewport.scroll(), 0);
    }

    #[test]
    fn scrolling_keeps_the_selected_row_visible() {
        let mut viewport = Viewport::new();
        viewport.move_by(7, 20, 5);
        assert_eq!(viewport.selected(), Some(7));
        assert_eq!(viewport.scroll(), 3);
        assert_visible(viewport, 20, 5);
        viewport.move_by(-4, 20, 5);
        assert_eq!(viewport.selected(), Some(3));
        assert_eq!(viewport.scroll(), 3);
        assert_visible(viewport, 20, 5);
        viewport.move_by(-3, 20, 5);
        assert_eq!(viewport.selected(), Some(0));
        assert_eq!(viewport.scroll(), 0);
    }

    #[test]
    fn paging_moves_by_the_visible_page_and_clamps() {
        let page = page_size(12);
        let mut viewport = Viewport::new();
        viewport.clamp(23, page);
        assert_eq!(viewport.selected(), Some(0));
        viewport.move_by(page as isize, 23, page);
        assert_eq!(viewport.selected(), Some(10));
        assert_visible(viewport, 23, page);
        viewport.move_by(page as isize, 23, page);
        assert_eq!(viewport.selected(), Some(20));
        assert_eq!(viewport.scroll(), 11);
        assert_visible(viewport, 23, page);
        viewport.move_by(page as isize, 23, page);
        assert_eq!(viewport.selected(), Some(22));
        assert_eq!(viewport.scroll(), 13);
        assert_visible(viewport, 23, page);
        viewport.move_by(-(page as isize), 23, page);
        assert_eq!(viewport.selected(), Some(12));
        assert_eq!(viewport.scroll(), 12);
        assert_visible(viewport, 23, page);
    }

    #[test]
    fn shrinking_and_growing_rows_keep_the_viewport_valid() {
        let mut viewport = Viewport::new();
        viewport.move_by(18, 20, 5);
        assert_eq!(viewport.selected(), Some(18));
        viewport.clamp(6, 5);
        assert_eq!(viewport.selected(), Some(5));
        assert_eq!(viewport.scroll(), 1);
        assert_visible(viewport, 6, 5);
        viewport.clamp(3, 5);
        assert_eq!(viewport.selected(), Some(2));
        assert_eq!(viewport.scroll(), 0);
        assert_visible(viewport, 3, 5);
        viewport.clamp(30, 5);
        assert_eq!(viewport.selected(), Some(2));
        assert_visible(viewport, 30, 5);
    }

    #[test]
    fn clearing_and_empty_results_remove_selection_and_scroll() {
        let mut viewport = Viewport::new();
        viewport.move_by(15, 20, 6);
        assert_eq!(viewport.scroll(), 10);
        viewport.clear();
        assert_eq!(viewport.selected(), None);
        assert_eq!(viewport.scroll(), 0);
        viewport.clamp(5, 4);
        assert_eq!(viewport.selected(), Some(0));
        viewport.clamp(0, 4);
        assert_eq!(viewport.selected(), None);
        assert_eq!(viewport.scroll(), 0);
        viewport.move_by(1, 0, 4);
        assert_eq!(viewport.selected(), None);
    }
}
