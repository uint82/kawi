use std::time::Duration;

use anyhow::{ensure, Result};

use super::fixture;
use super::{MARKER_LINE, PLUGIN_NAME};
use crate::corpus::IsolatedApp;
use crate::measure;
use crate::screen::{self, Frame};
use crate::session::Session;

const SAMPLE_TEXT: &str = "first sample line\nTODO: gate marker\nFIX: urgent marker\nlast line\n";
const FIX_MARKER_LINE: &str = "FIX: urgent marker";
const TODO_SIGN: char = 'T';
const FIX_SIGN: char = '!';
const TWO_MARKERS: &str = "2 markers: FIX 1, TODO 1";
const ONE_MARKER: &str = "1 markers: FIX 1";
const NO_MARKERS: &str = "no markers";
const STATUS_TWO: &str = "markers 2";
const STATUS_ONE: &str = "markers 1";
const SCAN_COMMAND: &[u8] = b":markers.scan\r";
const MOVE_DOWN: &[u8] = b"j";
const DELETE_LINE: &[u8] = b"dd";
const KEY_TIMEOUT: Duration = Duration::from_secs(5);
const MESSAGE_THROTTLE: Duration = Duration::from_secs(1);

pub fn verify() -> Result<()> {
    let app = IsolatedApp::new("markers-behavior")?;
    let sample = fixture::write_sample(&app, SAMPLE_TEXT)?;
    fixture::install_baseline(&app)?;
    let mut session = Session::spawn(fixture::command(&app, &sample, None))?;
    measure::await_startup(&mut session)?;
    measure::poll_plugin_ready(&mut session, PLUGIN_NAME)?;

    let frame = scan_and_wait(&mut session)?;
    ensure_clean(&frame)?;
    let initial_row = frame.cursor.0;
    session.send(MOVE_DOWN)?;
    let frame = session.wait_until(KEY_TIMEOUT, "todo marker cursor row", |frame| {
        frame.cursor.0 > initial_row
    })?;
    ensure_clean(&frame)?;

    session.send(DELETE_LINE)?;
    let frame = session.wait_until(KEY_TIMEOUT, "markers after deleting todo line", |frame| {
        frame.contains(ONE_MARKER)
            && frame.contains(STATUS_ONE)
            && !frame.contains(MARKER_LINE)
            && has_sign(frame, FIX_MARKER_LINE, FIX_SIGN)
    })?;
    ensure_clean(&frame)?;

    session.send(DELETE_LINE)?;
    let frame = session.wait_until(
        KEY_TIMEOUT,
        "markers cleared after deleting fix line",
        |frame| {
            !frame.contains(FIX_MARKER_LINE)
                && !frame.contains(ONE_MARKER)
                && !frame.contains(STATUS_ONE)
                && !frame.contains(STATUS_TWO)
        },
    )?;
    ensure_clean(&frame)?;

    session.settle(MESSAGE_THROTTLE)?;
    session.send(SCAN_COMMAND)?;
    let frame = session.wait_until(KEY_TIMEOUT, "empty markers scan message", |frame| {
        frame.contains(NO_MARKERS) && !frame.contains(STATUS_ONE)
    })?;
    ensure_clean(&frame)?;
    measure::quit(&mut session)?;
    Ok(())
}

fn scan_and_wait(session: &mut Session) -> Result<Frame> {
    session.send(SCAN_COMMAND)?;
    session.wait_until(KEY_TIMEOUT, "markers scan display", |frame| {
        has_sign(frame, MARKER_LINE, TODO_SIGN)
            && has_sign(frame, FIX_MARKER_LINE, FIX_SIGN)
            && frame.contains(TWO_MARKERS)
            && frame.contains(STATUS_TWO)
    })
}

fn has_sign(frame: &Frame, marker_line: &str, sign: char) -> bool {
    frame
        .lines
        .iter()
        .any(|line| line.starts_with(sign) && line.contains(marker_line))
}

fn ensure_clean(frame: &Frame) -> Result<()> {
    ensure!(
        screen::overlay(frame).is_none() && !screen::has_pager(frame),
        "unexpected overlay during markers behavior check\n{}",
        frame.screen_text()
    );
    Ok(())
}
