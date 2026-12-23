use std::ops::ControlFlow;

use ropey::{Rope, RopeSlice};
use tree_sitter::{ParseOptions, ParseState, Parser, Point, Range as TreeRange, Tree};

use super::{window_bounds, Document};
use crate::span::SyntaxRequest;
use crate::text;

pub(crate) fn parse_rope(
    parser: &mut Parser,
    text: &Rope,
    old: Option<&Tree>,
    is_cancelled: &dyn Fn() -> bool,
) -> Option<Tree> {
    parse_slice_with_cancel(parser, text.byte_slice(..), old, is_cancelled)
}

pub(crate) fn parse_slice(
    parser: &mut Parser,
    text: RopeSlice<'_>,
    old: Option<&Tree>,
) -> Option<Tree> {
    parse_slice_with_cancel(parser, text, old, &|| false)
}

fn parse_slice_with_cancel(
    parser: &mut Parser,
    text: RopeSlice<'_>,
    old: Option<&Tree>,
    is_cancelled: &dyn Fn() -> bool,
) -> Option<Tree> {
    let mut read = |offset: usize, _: Point| -> &str {
        if offset >= text.len_bytes() {
            ""
        } else {
            text.byte_slice(offset..).chunks().next().unwrap_or("")
        }
    };
    let mut cancelled = false;
    let mut progress = |_state: &ParseState| {
        if is_cancelled() {
            cancelled = true;
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut progress);
    let tree = parser.parse_with_options(&mut read, old, Some(options));
    if cancelled {
        None
    } else {
        tree
    }
}

impl Document {
    pub(super) fn reparse_full(&mut self, is_cancelled: &dyn Fn() -> bool) {
        let _ = self.parser.set_included_ranges(&[]);
        let old_tree = self.tree.take();
        self.tree = parse_rope(
            &mut self.parser,
            &self.text,
            old_tree.as_ref(),
            is_cancelled,
        );
        self.large = false;
        self.window_rows = 0..text::line_count(&self.text);
    }

    pub(super) fn parse_window(
        &mut self,
        request: &SyntaxRequest,
        is_cancelled: &dyn Fn() -> bool,
    ) {
        if is_cancelled() {
            return;
        }
        let window = window_bounds(&self.text, request.key.top, request.key.end);
        let range = TreeRange {
            start_byte: text::line_start(&self.text, window.start),
            end_byte: text::line_start(&self.text, window.end),
            start_point: text::point(&self.text, text::line_start(&self.text, window.start)),
            end_point: text::point(&self.text, text::line_start(&self.text, window.end)),
        };
        let _ = self.parser.set_included_ranges(&[range]);
        let old_tree = self.tree.take();
        self.tree = parse_rope(
            &mut self.parser,
            &self.text,
            old_tree.as_ref(),
            is_cancelled,
        );
        self.large = true;
        self.window_rows = window;
    }

    pub(super) fn window_covers(&self, request: &SyntaxRequest) -> bool {
        self.window_rows.start <= request.key.top && request.key.end <= self.window_rows.end
    }
}
