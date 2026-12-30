use crate::corpus::SAMPLE_FIRST_LINE;
use crate::fixture_text;

use super::{DRAFT_MARKER_LINE, MARKER_LINE};

const EDITING_LINES: usize = 256;
const EDITING_COLUMNS: usize = 80;
const LARGE_LINES: usize = 49_800;
const LARGE_COLUMNS: usize = 83;
const LARGE_BYTES: usize = LARGE_LINES * (LARGE_COLUMNS + 1);
const TEXT_LIMIT: usize = 4 * 1024 * 1024;
const LINE_LIMIT: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workload {
    Editing,
    LargeBuffer,
}

impl Workload {
    pub fn label(self) -> &'static str {
        match self {
            Self::Editing => "editing",
            Self::LargeBuffer => "large-buffer",
        }
    }

    pub fn fixture_text(self) -> String {
        match self {
            Self::Editing => build_fixture(EDITING_LINES, EDITING_COLUMNS, MARKER_LINE),
            Self::LargeBuffer => build_fixture(LARGE_LINES, LARGE_COLUMNS, DRAFT_MARKER_LINE),
        }
    }
}

fn build_fixture(lines: usize, columns: usize, first_line: &str) -> String {
    fixture_text::build_fixture(lines, columns, &[first_line, SAMPLE_FIRST_LINE])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures_repeat_deterministically() {
        for workload in [Workload::Editing, Workload::LargeBuffer] {
            assert_eq!(workload.fixture_text(), workload.fixture_text());
        }
    }

    #[test]
    fn editing_fixture_starts_with_a_marker_and_keeps_the_sample_line_visible() {
        let text = Workload::Editing.fixture_text();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), EDITING_LINES);
        assert!(lines[0].starts_with(MARKER_LINE));
        assert!(lines[1].starts_with(SAMPLE_FIRST_LINE));
        assert!(lines.iter().all(|line| line.len() == EDITING_COLUMNS));
    }

    #[test]
    fn large_fixture_nears_the_text_limit_within_the_line_limit() {
        let text = Workload::LargeBuffer.fixture_text();
        assert_eq!(text.len(), LARGE_BYTES);
        assert!(text.len() < TEXT_LIMIT);
        assert!(text.len() * 100 >= TEXT_LIMIT * 99);
        assert!(text.lines().count() <= LINE_LIMIT);
    }

    #[test]
    fn large_fixture_needs_one_typed_character_to_form_a_marker() {
        let text = Workload::LargeBuffer.fixture_text();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), LARGE_LINES);
        assert!(lines[0].starts_with(DRAFT_MARKER_LINE));
        assert!(!lines[0].starts_with(MARKER_LINE));
        assert!(lines[1].starts_with(SAMPLE_FIRST_LINE));
        assert!(lines.iter().all(|line| line.len() == LARGE_COLUMNS));
        assert!(format!("T{}", lines[0]).starts_with(MARKER_LINE));
    }
}
