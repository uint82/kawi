use anyhow::Result;

use super::{DRAFT_MARKER_LINE, MARKER_LINE};
use crate::corpus::SAMPLE_FIRST_LINE;
use crate::key_samples::{self, EditingSpec, NavigationSpec, RefreshSpec, TimedSamples};
use crate::screen::Frame;
use crate::session::Session;

const INSERT_CHAR: &[u8] = b"x";
const INSERT_MARKER_CHAR: &[u8] = b"T";
const EDITED_MARKER_LINE: &str = "xTODO: gate marker";
const TODO_SIGN: char = 'T';

pub fn editing_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    key_samples::editing_samples(
        session,
        count,
        &EditingSpec {
            original_line: MARKER_LINE,
            edited_line: EDITED_MARKER_LINE,
            insert_char: INSERT_CHAR,
            has_sign: has_todo_sign,
        },
    )
}

pub fn start_large_refresh(session: &mut Session) -> Result<()> {
    key_samples::start_refresh(
        session,
        &RefreshSpec {
            required_lines: &[SAMPLE_FIRST_LINE, DRAFT_MARKER_LINE],
            insert_char: INSERT_MARKER_CHAR,
            edited_line: MARKER_LINE,
        },
    )
}

pub fn navigation_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    key_samples::navigation_samples(
        session,
        count,
        &NavigationSpec {
            expected_line: MARKER_LINE,
            has_sign: has_todo_sign,
        },
    )
}

pub fn has_todo_sign(frame: &Frame) -> bool {
    frame
        .lines
        .iter()
        .any(|line| line.starts_with(TODO_SIGN) && line.contains(MARKER_LINE))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::has_todo_sign;
    use crate::screen::Frame;

    #[test]
    fn todo_sign_must_sit_at_the_start_of_the_marker_line() {
        let at = Instant::now();
        let with_sign = Frame {
            at,
            lines: vec!["T  1 TODO: gate marker".to_string()],
            cursor: (0, 0),
        };
        let without_sign = Frame {
            at,
            lines: vec!["   1 TODO: gate marker".to_string()],
            cursor: (0, 0),
        };
        assert!(has_todo_sign(&with_sign));
        assert!(!has_todo_sign(&without_sign));
    }
}
