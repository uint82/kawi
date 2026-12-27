use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::screen::{self, Frame};
use crate::session::Session;

const OLD_QUERY: &[u8] = b"file";
const NEW_QUERY_KEY: &[u8] = b"z";
const OLD_TITLE: &str = "Find Files: file";
const NEW_TITLE: &str = "Find Files: filez";
const OLD_PARTIAL_TIMEOUT: Duration = Duration::from_secs(15);
const NEW_QUERY_TIMEOUT: Duration = Duration::from_secs(10);
const OBSERVATION: Duration = Duration::from_millis(150);

pub fn measure_stale_cancel(session: &mut Session) -> Result<Duration> {
    session
        .send(OLD_QUERY)
        .context("failed to enter expensive stale query")?;
    session.wait_until(OLD_PARTIAL_TIMEOUT, "partial old query", is_old_partial)?;
    let query_sent = session.send(NEW_QUERY_KEY)?;
    let new_commit = observe_new_query(session, query_sent)?;
    let deadline = new_commit + OBSERVATION;
    while let Some(frame) = session.receive_until(deadline)? {
        check_new_frame(&frame)?;
    }
    observe_enter(session)?;
    Ok(new_commit.saturating_duration_since(query_sent))
}

fn observe_new_query(session: &mut Session, query_sent: Instant) -> Result<Instant> {
    let deadline = query_sent + NEW_QUERY_TIMEOUT;
    loop {
        let Some(frame) = session.receive_until(deadline)? else {
            bail!(
                "query change never committed within {NEW_QUERY_TIMEOUT:?}\n{}",
                frame_text(session)
            );
        };
        if frame.at <= query_sent {
            continue;
        }
        let overlay = screen::overlay(&frame).context("overlay closed after query change")?;
        if overlay.title == OLD_TITLE {
            continue;
        }
        if overlay.title != NEW_TITLE {
            bail!(
                "unexpected overlay title {:?} after query change\n{}",
                overlay.title,
                frame.screen_text()
            );
        }
        ensure_new_rows(&overlay, &frame)?;
        return Ok(frame.at);
    }
}

fn observe_enter(session: &mut Session) -> Result<()> {
    session
        .send(b"\r")
        .context("failed to press Enter after stale query")?;
    let deadline = Instant::now() + OBSERVATION;
    while let Some(frame) = session.receive_until(deadline)? {
        let overlay = screen::overlay(&frame)
            .context("Enter accepted a stale result and closed the overlay")?;
        if overlay.title != NEW_TITLE {
            bail!(
                "Enter exposed unexpected overlay title {:?}\n{}",
                overlay.title,
                frame.screen_text()
            );
        }
        ensure_new_rows(&overlay, &frame)?;
    }
    Ok(())
}

fn check_new_frame(frame: &Frame) -> Result<()> {
    let overlay = screen::overlay(frame).context("overlay closed while observing stale rows")?;
    if overlay.title != NEW_TITLE {
        bail!(
            "stale overlay title {:?} reappeared after new query committed\n{}",
            overlay.title,
            frame.screen_text()
        );
    }
    ensure_new_rows(&overlay, frame)
}

fn ensure_new_rows(overlay: &screen::Overlay, frame: &Frame) -> Result<()> {
    if overlay.has_result {
        bail!(
            "new query frame contains stale result rows\n{}",
            frame.screen_text()
        );
    }
    if overlay.matches_count() != Some(0) {
        bail!(
            "new query frame still reports stale matches: status={:?}\n{}",
            overlay.status,
            frame.screen_text()
        );
    }
    Ok(())
}

fn is_old_partial(frame: &Frame) -> bool {
    screen::overlay(frame).is_some_and(|overlay| {
        overlay.title == OLD_TITLE && overlay.is_partial() && overlay.has_result
    })
}

fn frame_text(session: &Session) -> String {
    session
        .last()
        .map_or_else(|_| "<no frame>".to_string(), Frame::screen_text)
}
