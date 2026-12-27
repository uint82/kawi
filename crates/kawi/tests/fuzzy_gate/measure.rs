use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use crate::corpus::{FILE_COUNT, SAMPLE_FIRST_LINE};
use crate::screen::{self, Frame, Overlay};
use crate::session::Session;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
const READY_TIMEOUT: Duration = Duration::from_secs(20);
const PAGER_TIMEOUT: Duration = Duration::from_secs(5);
const PAGER_CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const READY_RETRY_INTERVAL: Duration = Duration::from_millis(10);
const QUIET_SETTLE: Duration = Duration::from_millis(80);
const COMMAND_PROMPT_TIMEOUT: Duration = Duration::from_secs(5);
const FIRST_RESULT_TIMEOUT: Duration = Duration::from_secs(30);
const COMPLETE_TIMEOUT: Duration = Duration::from_secs(30);
const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const OVERLAY_CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);
const COMMAND_TEXT: &str = ":fuzzy-finder.find-files";
const COMMAND_LAUNCH: &[u8] = b":fuzzy-finder.find-files\r";
const QUICK_LAUNCH: &[u8] = b" pf";
const PLUGIN_LIST: &[u8] = b":plugin list\r";
const PAGER_CLOSE: &[u8] = b"q";
const ESCAPE: &[u8] = b"\x1b";
const QUIT: &[u8] = b":q!\r";
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const EMPTY_QUERY_TITLE: &str = "Find Files:";

pub fn await_startup(session: &mut Session) -> Result<()> {
    let frame = session.wait_until(STARTUP_TIMEOUT, "startup with sample file", |frame| {
        screen::has_normal_mode(frame) && frame.contains(SAMPLE_FIRST_LINE)
    })?;
    if screen::has_pager(&frame) || screen::overlay(&frame).is_some() {
        bail!("unexpected startup UI\n{}", frame.screen_text());
    }
    session.settle(QUIET_SETTLE)?;
    let last = session.last()?;
    if screen::has_pager(last) || screen::overlay(last).is_some() {
        bail!("unexpected startup UI\n{}", last.screen_text());
    }
    Ok(())
}

pub fn poll_plugin_ready(session: &mut Session) -> Result<()> {
    let deadline = Instant::now() + READY_TIMEOUT;
    let mut last_status = "missing".to_string();
    loop {
        if Instant::now() >= deadline {
            bail!(
                "fuzzy-finder did not become ready within {READY_TIMEOUT:?}; last status {last_status:?}\n{}",
                session.last()?.screen_text()
            );
        }
        session
            .send(PLUGIN_LIST)
            .context("failed to open plugin list")?;
        let frame = session.wait_until(PAGER_TIMEOUT, "plugin list pager", screen::has_pager)?;
        let status = screen::plugin_status(&frame).map(str::to_owned);
        session
            .send(PAGER_CLOSE)
            .context("failed to close plugin list pager")?;
        session.wait_until(PAGER_CLOSE_TIMEOUT, "plugin pager close", |frame| {
            !screen::has_pager(frame)
        })?;
        match status.as_deref() {
            Some("ready") => {
                session.settle(QUIET_SETTLE)?;
                return Ok(());
            }
            Some("starting" | "stopped") => {}
            Some(text) if text.starts_with("retry ") => {}
            Some(text) if text.starts_with("error") => {
                bail!("fuzzy-finder failed to start: {text}");
            }
            Some("not loaded" | "disabled") => {
                bail!("fuzzy-finder was not loaded: {status:?}");
            }
            Some(text) => last_status = text.to_string(),
            None => {
                bail!(
                    "plugin list pager has no fuzzy-finder status\n{}",
                    frame.screen_text()
                )
            }
        }
        thread::sleep(READY_RETRY_INTERVAL);
    }
}

pub fn warm_up(session: &mut Session) -> Result<()> {
    session
        .send(COMMAND_LAUNCH)
        .context("failed to start warm-up finder")?;
    wait_listing_complete(session)?;
    close_overlay(session)
}

pub fn measure_command_first(session: &mut Session) -> Result<Duration> {
    session
        .send(COMMAND_TEXT.as_bytes())
        .context("failed to type finder command")?;
    session.wait_until(COMMAND_PROMPT_TIMEOUT, "finder command prompt", |frame| {
        frame.contains(COMMAND_TEXT)
    })?;
    let sent = session
        .send(b"\r")
        .context("failed to run finder command")?;
    let frame = session.wait_until(FIRST_RESULT_TIMEOUT, "first command result", has_result)?;
    Ok(frame.at.saturating_duration_since(sent))
}

pub fn measure_shortcut_first(session: &mut Session) -> Result<Duration> {
    let sent = session
        .send(QUICK_LAUNCH)
        .context("failed to press finder shortcut")?;
    let frame = session.wait_until(FIRST_RESULT_TIMEOUT, "first shortcut result", has_result)?;
    Ok(frame.at.saturating_duration_since(sent))
}

pub fn wait_listing_complete(session: &mut Session) -> Result<()> {
    let frame = session.wait_until(COMPLETE_TIMEOUT, "complete 100k listing", |frame| {
        screen::overlay(frame).is_some_and(|overlay| is_complete_listing(&overlay))
    })?;
    ensure_listing_complete(&frame)
}

pub fn plugin_keypress_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    ensure_listing_complete(session.last()?)?;
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let down = index % 2 == 0;
        let expected = if down { "2/1000" } else { "1/1000" };
        let sent = session
            .send(if down { DOWN } else { UP })
            .context("failed to send navigation key")?;
        let frame =
            session.wait_until(KEY_RESPONSE_TIMEOUT, "plugin selection frame", |frame| {
                screen::overlay(frame).is_some_and(|overlay| {
                    is_complete_listing(&overlay) && overlay.position() == Some(expected)
                })
            })?;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

pub fn baseline_keypress_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    let initial = session.last()?.cursor;
    let mut previous = initial;
    let mut down_cursor = None;
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let down = index % 2 == 0;
        let sent = session
            .send(if down { DOWN } else { UP })
            .context("failed to send baseline navigation key")?;
        let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline cursor frame", |frame| {
            frame.cursor != previous
        })?;
        ensure!(
            screen::overlay(&frame).is_none() && !screen::has_pager(&frame),
            "unexpected overlay during baseline measurement\n{}",
            frame.screen_text()
        );
        if down {
            let expected = *down_cursor.get_or_insert(frame.cursor);
            ensure!(
                frame.cursor == expected,
                "baseline down cursor moved to {:?}, expected {expected:?}",
                frame.cursor
            );
        } else {
            ensure!(
                frame.cursor == initial,
                "baseline up cursor moved to {:?}, expected {initial:?}",
                frame.cursor
            );
        }
        previous = frame.cursor;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

pub fn close_overlay(session: &mut Session) -> Result<()> {
    session.send(ESCAPE).context("failed to close overlay")?;
    session.wait_until(OVERLAY_CLOSE_TIMEOUT, "overlay close", |frame| {
        screen::overlay(frame).is_none()
    })?;
    session.settle(QUIET_SETTLE)
}

pub fn quit(session: &mut Session) -> Result<()> {
    session.send(QUIT).context("failed to quit kawi")?;
    let status = session.wait_for_exit(EXIT_TIMEOUT)?;
    crate::corpus::require_success(status)
}

fn has_result(frame: &Frame) -> bool {
    screen::overlay(frame).is_some_and(|overlay| overlay.has_result)
}

fn is_complete_listing(overlay: &Overlay) -> bool {
    overlay.title == EMPTY_QUERY_TITLE
        && overlay.matches_count() == Some(FILE_COUNT)
        && overlay.is_complete()
}

fn ensure_listing_complete(frame: &Frame) -> Result<()> {
    let overlay = screen::overlay(frame).context("expected complete finder overlay")?;
    ensure!(
        overlay.title == EMPTY_QUERY_TITLE,
        "expected empty query title, got {:?}\n{}",
        overlay.title,
        frame.screen_text()
    );
    ensure!(
        overlay.matches_count() == Some(FILE_COUNT),
        "expected {FILE_COUNT} matches, got {:?}\n{}",
        overlay.matches_count(),
        frame.screen_text()
    );
    ensure!(
        overlay.is_complete(),
        "expected complete listing, status {:?}\n{}",
        overlay.status,
        frame.screen_text()
    );
    ensure!(
        overlay.position() == Some("1/1000"),
        "expected first selection, status {:?}\n{}",
        overlay.status,
        frame.screen_text()
    );
    Ok(())
}
