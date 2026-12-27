use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use crate::measure::{ensure_listing_complete, is_complete_listing, EMPTY_QUERY_TITLE};
use crate::pacing::KeyPacer;
use crate::screen;
use crate::session::Session;

const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const ENTER_INSERT: &[u8] = b"i";
const ESCAPE: &[u8] = b"\x1b";
const INSERT_CHAR: &[u8] = b"x";
const QUERY_CHAR: &[u8] = b"e";
const BACKSPACE: &[u8] = b"\x7f";
const QUERY_TITLE: &str = "Find Files: e";

pub fn plugin_navigation_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    ensure_listing_complete(session.last()?)?;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let down = index % 2 == 0;
        let expected = if down { "2/1000" } else { "1/1000" };
        let sent = send_paced(session, &mut pacer, if down { DOWN } else { UP })?;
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

pub fn plugin_query_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    ensure_listing_complete(session.last()?)?;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let typing = index % 2 == 0;
        let (input, title) = if typing {
            (QUERY_CHAR, QUERY_TITLE)
        } else {
            (BACKSPACE, EMPTY_QUERY_TITLE)
        };
        let sent = send_paced(session, &mut pacer, input)?;
        let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "plugin query frame", |frame| {
            screen::overlay(frame)
                .is_some_and(|overlay| overlay.title == title && overlay.has_result)
        })?;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

pub fn baseline_navigation_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    let initial = session.last()?.cursor;
    let mut previous = initial;
    let mut down_cursor = None;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let down = index % 2 == 0;
        let sent = send_paced(session, &mut pacer, if down { DOWN } else { UP })?;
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

pub fn baseline_edit_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    session
        .send(ENTER_INSERT)
        .context("failed to enter insert mode")?;
    let initial = session
        .wait_until(KEY_RESPONSE_TIMEOUT, "baseline insert mode", |frame| {
            screen::has_insert_mode(frame)
        })?
        .cursor;
    let typed_cursor = (initial.0, initial.1 + 1);
    let mut previous = initial;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let typing = index % 2 == 0;
        let sent = send_paced(
            session,
            &mut pacer,
            if typing { INSERT_CHAR } else { BACKSPACE },
        )?;
        let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline edit frame", |frame| {
            screen::has_insert_mode(frame) && frame.cursor != previous
        })?;
        ensure!(
            screen::overlay(&frame).is_none() && !screen::has_pager(&frame),
            "unexpected overlay during baseline edit measurement\n{}",
            frame.screen_text()
        );
        let expected = if typing { typed_cursor } else { initial };
        ensure!(
            frame.cursor == expected,
            "baseline edit cursor moved to {:?}, expected {expected:?}",
            frame.cursor
        );
        previous = frame.cursor;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    session
        .send(ESCAPE)
        .context("failed to leave insert mode")?;
    session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline normal mode", |frame| {
        screen::has_normal_mode(frame)
    })?;
    Ok(samples)
}

fn send_paced(session: &mut Session, pacer: &mut KeyPacer, input: &[u8]) -> Result<Instant> {
    pacer.wait_before_key();
    session.send(input).context("failed to send sampled key")
}
