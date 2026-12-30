use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use super::pacing::{InFlightPacer, MixedPacer};
use crate::corpus::SAMPLE_FIRST_LINE;
use crate::metrics::KEY_ADDED_LIMIT;
use crate::screen::{self, Frame};
use crate::session::Session;

const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const COPY_STALL_THRESHOLD: Duration = KEY_ADDED_LIMIT;
const ENTER_INSERT: &[u8] = b"i";
const ESCAPE: &[u8] = b"\x1b";
const INSERT_CHAR: &[u8] = b"x";
const BACKSPACE: &[u8] = b"\x7f";
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const EDITED_FIRST_LINE: &str = "xfirst sample line";
const SAMPLE_SIGN: char = '┃';

pub struct TimedSamples {
    pub latencies: Vec<Duration>,
    pub signs: SignEvidence,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SignEvidence {
    pub saw_sign: bool,
    pub saw_copy_stall: bool,
}

struct SignWatch {
    start: Instant,
    first_sign_at: Option<Instant>,
}

impl SignWatch {
    fn new(start: Instant) -> Self {
        Self {
            start,
            first_sign_at: None,
        }
    }

    fn observe(&mut self, frame: &Frame) {
        if self.first_sign_at.is_some() || frame.at < self.start || !has_sample_sign(frame) {
            return;
        }
        self.first_sign_at = Some(frame.at);
    }

    fn into_evidence(self, saw_copy_stall: bool) -> SignEvidence {
        SignEvidence {
            saw_sign: self.first_sign_at.is_some(),
            saw_copy_stall,
        }
    }
}

pub fn editing_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    let initial = enter_insert(session)?;
    let typed_cursor = shifted(initial, 1);
    let mut pacer = MixedPacer::default();
    let start = Instant::now();
    let mut watch = SignWatch::new(start);
    let mut latencies = Vec::with_capacity(count);
    for index in 0..count {
        let typing = index % 2 == 0;
        pacer.wait_before_key();
        let sent = session
            .send(if typing { INSERT_CHAR } else { BACKSPACE })
            .context("failed to send sampled edit key")?;
        let expected_cursor = if typing { typed_cursor } else { initial };
        let frame = wait_observed(session, &mut watch, "edit key frame", |frame| {
            frame.at >= sent
                && frame.cursor == expected_cursor
                && screen::has_insert_mode(frame)
                && shows_edit(frame, typing)
        })?;
        ensure_clean(&frame, "edit key frame")?;
        latencies.push(frame.at.saturating_duration_since(sent));
    }
    leave_insert(session, &mut watch)?;
    Ok(TimedSamples {
        latencies,
        signs: watch.into_evidence(false),
    })
}

pub fn start_in_flight_refresh(session: &mut Session) -> Result<()> {
    let last = session.last()?;
    ensure!(
        screen::has_normal_mode(last) && last.contains(SAMPLE_FIRST_LINE),
        "in-flight fixture is not ready in normal mode\n{}",
        last.screen_text()
    );
    let initial = enter_insert(session)?;
    let sent = session
        .send(INSERT_CHAR)
        .context("failed to start in-flight edit")?;
    session.wait_until(KEY_RESPONSE_TIMEOUT, "in-flight edit frame", |frame| {
        frame.at >= sent
            && screen::has_insert_mode(frame)
            && frame.cursor == shifted(initial, 1)
            && frame.contains(EDITED_FIRST_LINE)
    })?;
    session
        .send(ESCAPE)
        .context("failed to leave in-flight insert mode")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "in-flight edit commit", |frame| {
        screen::has_normal_mode(frame) && frame.contains(EDITED_FIRST_LINE)
    })?;
    ensure_clean(&frame, "in-flight edit commit")
}

pub fn navigation_samples(session: &mut Session, count: usize) -> Result<TimedSamples> {
    let frame = session.last()?;
    ensure_clean(frame, "in-flight navigation start")?;
    ensure!(
        screen::has_normal_mode(frame) && frame.contains(EDITED_FIRST_LINE),
        "in-flight edit is not ready in normal mode\n{}",
        frame.screen_text()
    );
    let initial = frame.cursor;
    let mut previous = initial;
    let mut down_cursor = None;
    let mut pacer = InFlightPacer::default();
    let start = Instant::now();
    let mut watch = SignWatch::new(start);
    let mut latencies = Vec::with_capacity(count);
    let mut committed_latencies = Vec::with_capacity(count);
    for index in 0..count {
        let down = index % 2 == 0;
        pacer.wait_before_key();
        let sent = session
            .send(if down { DOWN } else { UP })
            .context("failed to send sampled navigation key")?;
        let frame = wait_observed(session, &mut watch, "navigation key frame", |frame| {
            frame.at >= sent && frame.cursor != previous
        })?;
        ensure_clean(&frame, "navigation key frame")?;
        ensure!(
            screen::has_normal_mode(&frame),
            "navigation left normal mode\n{}",
            frame.screen_text()
        );
        if down {
            let expected = *down_cursor.get_or_insert(frame.cursor);
            ensure!(
                frame.cursor == expected,
                "down cursor moved to {:?}, expected {expected:?}",
                frame.cursor
            );
        } else {
            ensure!(
                frame.cursor == initial,
                "up cursor moved to {:?}, expected {initial:?}",
                frame.cursor
            );
        }
        previous = frame.cursor;
        let latency = frame.at.saturating_duration_since(sent);
        latencies.push(latency);
        committed_latencies.push((frame.at, latency));
    }
    let saw_copy_stall = has_copy_stall_before(watch.first_sign_at, &committed_latencies);
    Ok(TimedSamples {
        latencies,
        signs: watch.into_evidence(saw_copy_stall),
    })
}

fn has_copy_stall_before(
    first_sign_at: Option<Instant>,
    committed_latencies: &[(Instant, Duration)],
) -> bool {
    first_sign_at.is_some_and(|sign_at| {
        committed_latencies
            .iter()
            .any(|(committed, latency)| *committed <= sign_at && *latency > COPY_STALL_THRESHOLD)
    })
}

fn enter_insert(session: &mut Session) -> Result<(u16, u16)> {
    session
        .send(ENTER_INSERT)
        .context("failed to enter insert mode")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "insert mode", |frame| {
        screen::has_insert_mode(frame)
    })?;
    ensure_clean(&frame, "insert mode")?;
    Ok(frame.cursor)
}

fn leave_insert(session: &mut Session, watch: &mut SignWatch) -> Result<()> {
    session
        .send(ESCAPE)
        .context("failed to leave insert mode")?;
    let frame = wait_observed(session, watch, "normal mode after edit", |frame| {
        screen::has_normal_mode(frame)
    })?;
    ensure_clean(&frame, "edit exit")
}

fn wait_observed<F>(
    session: &mut Session,
    watch: &mut SignWatch,
    what: &str,
    mut predicate: F,
) -> Result<Frame>
where
    F: FnMut(&Frame) -> bool,
{
    let deadline = Instant::now() + KEY_RESPONSE_TIMEOUT;
    loop {
        let Some(frame) = session.receive_until(deadline)? else {
            let screen = session.last().map(Frame::screen_text).unwrap_or_default();
            bail!("timed out after {KEY_RESPONSE_TIMEOUT:?} waiting for {what}\n{screen}");
        };
        watch.observe(&frame);
        if predicate(&frame) {
            return Ok(frame);
        }
    }
}

fn has_sample_sign(frame: &Frame) -> bool {
    frame
        .lines
        .iter()
        .any(|line| line.contains(SAMPLE_SIGN) && line.contains(SAMPLE_FIRST_LINE))
}

fn shows_edit(frame: &Frame, typing: bool) -> bool {
    if typing {
        frame.contains(EDITED_FIRST_LINE)
    } else {
        frame.contains(SAMPLE_FIRST_LINE) && !frame.contains(EDITED_FIRST_LINE)
    }
}

fn ensure_clean(frame: &Frame, phase: &str) -> Result<()> {
    ensure!(
        screen::overlay(frame).is_none() && !screen::has_pager(frame),
        "unexpected overlay during {phase}\n{}",
        frame.screen_text()
    );
    Ok(())
}

fn shifted(cursor: (u16, u16), columns: u16) -> (u16, u16) {
    (cursor.0, cursor.1 + columns)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{has_copy_stall_before, COPY_STALL_THRESHOLD};

    #[test]
    fn copy_stall_must_precede_a_visible_sign_and_exceed_the_limit() {
        let start = Instant::now();
        let sign_at = start + Duration::from_millis(100);
        let over_limit = COPY_STALL_THRESHOLD + Duration::from_nanos(1);
        assert!(!has_copy_stall_before(None, &[(start, over_limit)]));
        assert!(!has_copy_stall_before(
            Some(sign_at),
            &[(start, COPY_STALL_THRESHOLD)]
        ));
        assert!(!has_copy_stall_before(
            Some(sign_at),
            &[(sign_at + Duration::from_nanos(1), over_limit)]
        ));
        assert!(has_copy_stall_before(
            Some(sign_at),
            &[(sign_at, over_limit)]
        ));
    }
}
