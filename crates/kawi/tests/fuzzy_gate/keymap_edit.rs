use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};

use crate::corpus::{IsolatedApp, SAMPLE_FIRST_LINE};
use crate::measure;
use crate::metrics;
use crate::pacing::KeyPacer;
use crate::screen::{self, Frame};
use crate::session::Session;

const PLUGIN_NAME: &str = "keymap-edit";
const COMPONENT_NAME: &str = "keymap-edit.wasm";
const UPPER_SAMPLE_FIRST_LINE: &str = "First sample line";
const TOGGLE_KEY: &[u8] = b"\x1b[15~";
const RESET_CURSOR: &[u8] = b"0";
const KEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);

pub fn run_spike() -> Result<()> {
    let baseline_p99 = measure_baseline()?;
    let plugin_p99 = measure_plugin()?;
    let added_p99 = plugin_p99.saturating_sub(baseline_p99);
    println!(
        "keymap edit spike p99 over {} samples: plugin={:.3}ms baseline={:.3}ms added={:.3}ms",
        metrics::KEY_SAMPLES,
        millis(plugin_p99),
        millis(baseline_p99),
        millis(added_p99),
    );
    ensure!(
        added_p99 <= metrics::KEY_ADDED_LIMIT,
        "keymap edit p99 added {:.3}ms (plugin {:.3}ms, baseline {:.3}ms), limit {:.3}ms",
        millis(added_p99),
        millis(plugin_p99),
        millis(baseline_p99),
        millis(metrics::KEY_ADDED_LIMIT)
    );
    Ok(())
}

fn measure_baseline() -> Result<Duration> {
    let app = IsolatedApp::new("keymap-spike-baseline")?;
    let sample = prepare_sample(&app)?;
    let command = app.command_in(&sample, app.root());
    let mut session = Session::spawn(command)?;
    measure::await_startup(&mut session)?;
    let mut samples = baseline_edit_samples(&mut session, metrics::KEY_SAMPLES)?;
    measure::quit(&mut session)?;
    Ok(metrics::p99(&mut samples))
}

fn measure_plugin() -> Result<Duration> {
    let app = IsolatedApp::new("keymap-spike-plugin")?;
    let sample = prepare_sample(&app)?;
    install_fixture(&app)?;
    let command = app.command_in(&sample, app.root());
    let mut session = Session::spawn(command)?;
    measure::await_startup(&mut session)?;
    measure::poll_plugin_ready(&mut session, PLUGIN_NAME)?;
    let mut samples = plugin_edit_samples(&mut session, metrics::KEY_SAMPLES)?;
    measure::quit(&mut session)?;
    Ok(metrics::p99(&mut samples))
}

fn prepare_sample(app: &IsolatedApp) -> Result<PathBuf> {
    let sample = app.root().join("sample.txt");
    fs::write(&sample, format!("{SAMPLE_FIRST_LINE}\n"))
        .with_context(|| format!("failed to write sample at {}", sample.display()))?;
    Ok(sample)
}

fn install_fixture(app: &IsolatedApp) -> Result<()> {
    let component = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kawi-plugin/tests/fixtures/wasm")
        .join(COMPONENT_NAME);
    let bytes = fs::read(&component)
        .with_context(|| format!("failed to read fixture {}", component.display()))?;
    let digest = format!("sha256:{:x}", Sha256::digest(&bytes));
    let manifest = format!(
        r#"name = "{PLUGIN_NAME}"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "{COMPONENT_NAME}"
sha256 = "{digest}"
timeout_ms = 5000

[capabilities]
"editor.commands" = true
"editor.keymaps" = true
"editor.read" = true
"editor.write" = true

[[activation_events]]
event = "on_startup"
"#
    );
    app.install_component(PLUGIN_NAME, &manifest, COMPONENT_NAME, &bytes)
}

fn baseline_edit_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    let initial = session.last()?.cursor;
    let edited = (initial.0, initial.1 + 1);
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let sent = send_paced(session, &mut pacer, b"~")?;
        let frame = wait_for_edit(session, index % 2 == 0)?;
        ensure!(
            frame.cursor == edited,
            "baseline cursor moved to {:?}, expected {edited:?}",
            frame.cursor
        );
        samples.push(frame.at.saturating_duration_since(sent));
        reset_cursor(session, initial)?;
    }
    Ok(samples)
}

fn plugin_edit_samples(session: &mut Session, count: usize) -> Result<Vec<Duration>> {
    let initial = session.last()?.cursor;
    let mut pacer = KeyPacer::default();
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let sent = send_paced(session, &mut pacer, TOGGLE_KEY)?;
        let frame = wait_for_edit(session, index % 2 == 0)?;
        ensure!(
            frame.cursor == initial,
            "plugin edit cursor moved to {:?}, expected {initial:?}",
            frame.cursor
        );
        samples.push(frame.at.saturating_duration_since(sent));
    }
    Ok(samples)
}

fn wait_for_edit(session: &mut Session, is_upper: bool) -> Result<Frame> {
    let expected = if is_upper {
        UPPER_SAMPLE_FIRST_LINE
    } else {
        SAMPLE_FIRST_LINE
    };
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "visible edit frame", |frame| {
        screen::has_normal_mode(frame) && frame.contains(expected)
    })?;
    ensure!(
        screen::overlay(&frame).is_none() && !screen::has_pager(&frame),
        "unexpected overlay during keymap edit measurement\n{}",
        frame.screen_text()
    );
    Ok(frame)
}

fn reset_cursor(session: &mut Session, initial: (u16, u16)) -> Result<()> {
    session
        .send(RESET_CURSOR)
        .context("failed to reset cursor")?;
    let frame = session.wait_until(KEY_RESPONSE_TIMEOUT, "cursor reset", |frame| {
        frame.cursor == initial
    })?;
    ensure!(
        screen::has_normal_mode(&frame)
            && screen::overlay(&frame).is_none()
            && !screen::has_pager(&frame),
        "unexpected UI after cursor reset\n{}",
        frame.screen_text()
    );
    Ok(())
}

fn send_paced(session: &mut Session, pacer: &mut KeyPacer, input: &[u8]) -> Result<Instant> {
    pacer.wait_before_key();
    session.send(input).context("failed to send sampled key")
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
