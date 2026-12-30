use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use crate::metrics::KEY_ADDED_LIMIT;
use crate::pacing::{InFlightPacer, MixedPacer};
use crate::screen::{self, Frame};
use crate::session::Session;

const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const COPY_STALL_THRESHOLD: Duration = KEY_ADDED_LIMIT;
const ENTER_INSERT: &[u8] = b"i";
const ESCAPE: &[u8] = b"\x1b";
const BACKSPACE: &[u8] = b"\x7f";
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";

pub struct EditingSpec<'a> {
    pub original_line: &'a str,
    pub edited_line: &'a str,
    pub insert_char: &'a [u8],
    pub has_sign: fn(&Frame) -> bool,
}

pub struct RefreshSpec<'a> {
    pub required_lines: &'a [&'a str],
    pub insert_char: &'a [u8],
    pub edited_line: &'a str,
}

pub struct NavigationSpec<'a> {
    pub expected_line: &'a str,
    pub has_sign: fn(&Frame) -> bool,
}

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
    has_sign: fn(&Frame) -> bool,
}

impl SignWatch {
    fn new(start: Instant, has_sign: fn(&Frame) -> bool) -> Self {
        Self {
            start,
            first_sign_at: None,
            has_sign,
        }
    }

    fn observe(&mut self, frame: &Frame) {
        if self.first_sign_at.is_some() || frame.at < self.start || !(self.has_sign)(frame) {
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

pub fn editing_samples(
    session: &mut Session,
    count: usize,
    spec: &EditingSpec<'_>,
) -> Result<TimedSamples> {
    let initial = enter_insert(session)?;
    let typed_cursor = shifted(initial, 1);
    let mut pacer = MixedPacer::default();
    let start = Instant::now();
    let mut watch = SignWatch::new(start, spec.has_sign);
    let mut latencies = Vec::with_capacity(count);
    for index in 0..count {
        let typing = index % 2 == 0;
        pacer.wait_before_key();
        let sent = session
            .send(if typing { spec.insert_char } else { BACKSPACE })
            .context("failed to send sampled edit key")?;
        let expected_cursor = if typing { typed_cursor } else { initial };
        let frame = wait_observed(session, &mut watch, "edit key frame", |frame| {
            frame.at >= sent
                && frame.cursor == expected_cursor
                && screen::has_insert_mode(frame)
                && shows_edit(frame, typing, spec)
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

pub fn start_refresh(session: &mut Session, spec: &RefreshSpec<'_>) -> Result<()> {
    let last = session.last()?;
    ensure!(
        screen::has_normal_mode(last) && spec.required_lines.iter().all(|line| last.contains(line)),
        "refresh fixture is not ready in normal mode\n{}",
        last.screen_text()
    );
    let initial = enter_insert(session)?;
    let sent = session
        .send(spec.insert_char)
        .context("failed to start refresh edit")?;
    session.wait_until(KEY_RESPONSE_TIMEOUT, "refresh edit frame", |frame| {
        frame.at >= sent
            && screen::has_insert_mode(frame)
            && frame.cursor == shifted(initial, 1)
            && frame.contains(spec.edited_line)
    })?;
    session
        .send(ESCAPE)
        .context("failed to leave refresh insert mode")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "refresh edit commit", |frame| {
        screen::has_normal_mode(frame) && frame.contains(spec.edited_line)
    })?;
    ensure_clean(&frame, "refresh edit commit")
}

pub fn navigation_samples(
    session: &mut Session,
    count: usize,
    spec: &NavigationSpec<'_>,
) -> Result<TimedSamples> {
    let frame = session.last()?;
    ensure_clean(frame, "navigation start")?;
    ensure!(
        screen::has_normal_mode(frame) && frame.contains(spec.expected_line),
        "refresh edit is not ready in normal mode\n{}",
        frame.screen_text()
    );
    let initial = frame.cursor;
    let mut previous = initial;
    let mut down_cursor = None;
    let mut pacer = InFlightPacer::default();
    let start = Instant::now();
    let mut watch = SignWatch::new(start, spec.has_sign);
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

fn shows_edit(frame: &Frame, typing: bool, spec: &EditingSpec<'_>) -> bool {
    if typing {
        frame.contains(spec.edited_line)
    } else {
        frame.contains(spec.original_line) && !frame.contains(spec.edited_line)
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
