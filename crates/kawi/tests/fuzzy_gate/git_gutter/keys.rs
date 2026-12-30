use anyhow::Result;

use crate::corpus::SAMPLE_FIRST_LINE;
use crate::key_samples::{self, EditingSpec, NavigationSpec, RefreshSpec, TimedSamples};
use crate::screen::Frame;
use crate::session::Session;

const INSERT_CHAR: &[u8] = b"x";
const EDITED_FIRST_LINE: &str = "xfirst sample line";
const SAMPLE_SIGN: char = '┃';

pub fn editing_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    key_samples::editing_samples(
        session,
        count,
        &EditingSpec {
            original_line: SAMPLE_FIRST_LINE,
            edited_line: EDITED_FIRST_LINE,
            insert_char: INSERT_CHAR,
            has_sign: has_sample_sign,
        },
    )
}

pub fn start_in_flight_refresh(session: &mut Session) -> Result<()> {
    key_samples::start_refresh(
        session,
        &RefreshSpec {
            required_lines: &[SAMPLE_FIRST_LINE],
            insert_char: INSERT_CHAR,
            edited_line: EDITED_FIRST_LINE,
        },
    )
}

pub fn navigation_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    key_samples::navigation_samples(
        session,
        count,
        &NavigationSpec {
            expected_line: EDITED_FIRST_LINE,
            has_sign: has_sample_sign,
        },
    )
}

fn has_sample_sign(frame: &Frame) -> bool {
    frame
        .lines
        .iter()
        .any(|line| line.contains(SAMPLE_SIGN) && line.contains(SAMPLE_FIRST_LINE))
}
