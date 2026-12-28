use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use crate::corpus::IsolatedApp;
use crate::measure;
use crate::metrics::{self, MemoryStats};
use crate::pacing::KeyPacer;
use crate::screen::{self, Frame};
use crate::session::Session;

use super::workload::{
    self, Operation, Workload, ADDED_PREFIX, CHANGED_PREFIX, TARGET, TARGET_LEN, TITLE_TARGET,
    UPPER_TARGET,
};
use super::SAMPLES;

const PLUGIN_NAME: &str = "surround";
const SAMPLE_NAME: &str = "surround-gate.txt";
const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
const SETTLE_QUIET: Duration = Duration::from_millis(80);
const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const TOGGLE_CASE: &[u8] = b"~";
const RESET_NORMAL_CURSOR: &[u8] = b"0";
const SELECT_TARGET: &[u8] = b"ve";

pub struct PluginMeasurement {
    pub p99: Duration,
    pub memory: MemoryStats,
}

pub fn measure_baseline(workload: Workload, run: usize) -> Result<Duration> {
    let app = IsolatedApp::new(&format!("surround-{}-baseline-{run}", workload.label()))?;
    let sample = prepare_sample(&app, workload)?;
    let mut session = Session::spawn(app.command_in(&sample, app.root()))?;
    await_startup(&mut session)?;
    let initial = ready_cursor(&session)?;
    let visual = workload.is_visual();
    let mut samples = if visual {
        visual_baseline_samples(&mut session, initial)?
    } else {
        normal_baseline_samples(&mut session, initial)?
    };
    if visual {
        leave_visual(&mut session)?;
    }
    measure::quit(&mut session)?;
    Ok(metrics::p99(&mut samples))
}

pub fn measure_plugin(workload: Workload, run: usize) -> Result<PluginMeasurement> {
    let app = IsolatedApp::new(&format!("surround-{}-plugin-{run}", workload.label()))?;
    let sample = prepare_sample(&app, workload)?;
    app.install_example(PLUGIN_NAME)?;
    let report_path = app.memory_report_path();
    let mut command = app.command_in(&sample, app.root());
    command.env("KAWI_PLUGIN_MEMORY_REPORT", &report_path);
    let mut session = Session::spawn(command)?;
    await_startup(&mut session)?;
    measure::poll_plugin_ready(&mut session, PLUGIN_NAME)?;
    let initial = ready_cursor(&session)?;
    let visual = workload.is_visual();
    let mut samples = if visual {
        visual_plugin_samples(&mut session, initial)?
    } else {
        normal_plugin_samples(&mut session, initial)?
    };
    if visual {
        leave_visual(&mut session)?;
    }
    measure::quit(&mut session)?;
    let memory = metrics::read_memory_report(&report_path, PLUGIN_NAME)?;
    Ok(PluginMeasurement {
        p99: metrics::p99(&mut samples),
        memory,
    })
}

fn prepare_sample(app: &IsolatedApp, workload: Workload) -> Result<PathBuf> {
    let path = app.root().join(SAMPLE_NAME);
    let text = workload::fixture_text(workload)?;
    fs::write(&path, text)
        .with_context(|| format!("failed to write gate buffer {}", path.display()))?;
    Ok(path)
}

fn await_startup(session: &mut Session) -> Result<()> {
    let frame = session.wait_until(STARTUP_TIMEOUT, "startup with surround buffer", |frame| {
        screen::has_normal_mode(frame) && frame.contains(TARGET)
    })?;
    ensure_clean(&frame, "startup")?;
    session.settle(SETTLE_QUIET)?;
    ensure_clean(session.last()?, "startup settle")
}

fn ready_cursor(session: &Session) -> Result<(u16, u16)> {
    let frame = session.last()?;
    ensure_clean(frame, "ready editor")?;
    ensure!(
        screen::has_normal_mode(frame) && frame.contains(TARGET),
        "surround buffer is not ready in normal mode\n{}",
        frame.screen_text()
    );
    Ok(frame.cursor)
}

fn normal_baseline_samples(session: &mut Session, initial: (u16, u16)) -> Result<Vec<Duration>> {
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(SAMPLES);
    let edited = shifted(initial, 1);
    for index in 0..SAMPLES {
        let expected = toggle_word(index % 2 == 0, TITLE_TARGET);
        let sent = send_chord_paced(session, &mut pacer, TOGGLE_CASE)?;
        let frame =
            session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline normal toggle", |frame| {
                screen::has_normal_mode(frame) && frame.contains(expected) && frame.cursor == edited
            })?;
        ensure_clean(&frame, "baseline normal toggle")?;
        samples.push(frame.at.saturating_duration_since(sent));
        reset_normal_cursor(session, initial, expected)?;
    }
    Ok(samples)
}

fn reset_normal_cursor(session: &mut Session, initial: (u16, u16), expected: &str) -> Result<()> {
    session
        .send(RESET_NORMAL_CURSOR)
        .context("failed to reset baseline cursor")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline cursor reset", |frame| {
        screen::has_normal_mode(frame) && frame.contains(expected) && frame.cursor == initial
    })?;
    ensure_clean(&frame, "baseline cursor reset")
}

fn visual_baseline_samples(session: &mut Session, initial: (u16, u16)) -> Result<Vec<Duration>> {
    select_target(session, initial, TARGET)?;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(SAMPLES);
    for index in 0..SAMPLES {
        let expected = toggle_word(index % 2 == 0, UPPER_TARGET);
        let sent = send_chord_paced(session, &mut pacer, TOGGLE_CASE)?;
        let frame =
            session.wait_until(KEY_RESPONSE_TIMEOUT, "baseline visual toggle", |frame| {
                screen::has_normal_mode(frame)
                    && frame.contains(expected)
                    && frame.cursor == initial
            })?;
        ensure_clean(&frame, "baseline visual toggle")?;
        samples.push(frame.at.saturating_duration_since(sent));
        select_target(session, initial, expected)?;
    }
    Ok(samples)
}

fn leave_visual(session: &mut Session) -> Result<()> {
    session
        .send(b"\x1b")
        .context("failed to leave visual mode")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "visual exit", |frame| {
        screen::has_normal_mode(frame)
    })?;
    ensure_clean(&frame, "visual exit")
}

fn select_target(session: &mut Session, initial: (u16, u16), expected: &str) -> Result<()> {
    session
        .send(SELECT_TARGET)
        .context("failed to select surround target")?;
    let selected = shifted(initial, TARGET_LEN - 1);
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "surround target selection", |frame| {
        screen::has_visual_mode(frame) && frame.contains(expected) && frame.cursor == selected
    })?;
    ensure_clean(&frame, "surround target selection")
}

fn normal_plugin_samples(session: &mut Session, initial: (u16, u16)) -> Result<Vec<Duration>> {
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(SAMPLES);
    for index in 0..SAMPLES {
        let operation = Operation::for_sample(index);
        let sent = send_chord_paced(session, &mut pacer, operation.chord())?;
        let expected = normal_plugin_cursor(initial, operation);
        let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "plugin normal edit", |frame| {
            screen::has_normal_mode(frame)
                && shows_edit(frame, operation)
                && frame.cursor == expected
        })?;
        ensure_clean(&frame, "plugin normal edit")?;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

fn visual_plugin_samples(session: &mut Session, initial: (u16, u16)) -> Result<Vec<Duration>> {
    select_target(session, initial, TARGET)?;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(SAMPLES);
    for index in 0..SAMPLES {
        let operation = Operation::for_sample(index);
        let sent = send_chord_paced(session, &mut pacer, operation.chord())?;
        let expected = visual_plugin_cursor(initial, operation);
        let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "plugin visual edit", |frame| {
            screen::has_visual_mode(frame)
                && shows_edit(frame, operation)
                && frame.cursor == expected
        })?;
        ensure_clean(&frame, "plugin visual edit")?;
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

fn normal_plugin_cursor(initial: (u16, u16), operation: Operation) -> (u16, u16) {
    // The opening delimiter shifts the original cursor character one column right.
    let columns = usize::from(operation != Operation::Delete);
    shifted(initial, columns)
}

fn visual_plugin_cursor(initial: (u16, u16), operation: Operation) -> (u16, u16) {
    // Wrapping moves the selected range one column right; deleting moves it back.
    let columns = match operation {
        Operation::Add | Operation::Change => TARGET_LEN,
        Operation::Delete => TARGET_LEN - 1,
    };
    shifted(initial, columns)
}

fn shows_edit(frame: &Frame, operation: Operation) -> bool {
    match operation {
        Operation::Add => frame.contains(ADDED_PREFIX),
        Operation::Change => frame.contains(CHANGED_PREFIX),
        Operation::Delete => {
            frame.contains(TARGET)
                && !frame.contains(ADDED_PREFIX)
                && !frame.contains(CHANGED_PREFIX)
        }
    }
}

fn toggle_word(upper: bool, upper_word: &'static str) -> &'static str {
    if upper {
        upper_word
    } else {
        TARGET
    }
}

fn shifted(cursor: (u16, u16), columns: usize) -> (u16, u16) {
    (cursor.0, cursor.1 + columns as u16)
}

fn send_chord_paced(session: &mut Session, pacer: &mut KeyPacer, chord: &[u8]) -> Result<Instant> {
    let mut sent = Instant::now();
    for key in chord {
        pacer.wait_before_key();
        sent = session
            .send(std::slice::from_ref(key))
            .context("failed to send sampled chord key")?;
    }
    Ok(sent)
}

fn ensure_clean(frame: &Frame, phase: &str) -> Result<()> {
    ensure!(
        screen::overlay(frame).is_none() && !screen::has_pager(frame),
        "unexpected overlay during {phase}\n{}",
        frame.screen_text()
    );
    Ok(())
}
