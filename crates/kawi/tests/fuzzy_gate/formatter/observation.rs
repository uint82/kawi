use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use super::fixture;
use super::shim;
use super::support::{Running, Rustfmt, Settings};
use crate::measure;
use crate::screen;

const SLOW_TIMEOUT_MS: u64 = 1000;
const NON_READ_TIMEOUT_MS: u64 = 100;
const INVOCATION_BUDGET: Duration = Duration::from_secs(5);
const RESTART_TIMEOUT_MS: u64 = SLOW_TIMEOUT_MS;
const START_TIMEOUT: Duration = Duration::from_secs(5);
const KILL_TIMEOUT: Duration = Duration::from_secs(1);
const RESTART_SETTLE: Duration = Duration::from_millis(200);
const PLUGIN_NAME: &str = fixture::PLUGIN_NAME;

pub fn run() -> Result<()> {
    check_manual_input_delivery()?;
    println!("formatter validation: manual stdin capture and cancellation passed");
    check_after_save_input_delivery()?;
    println!("formatter validation: after-save payload and pre-start save passed");
    check_timeout()?;
    println!("formatter validation: timeout passed");
    check_nonreading_input()?;
    println!("formatter validation: non-reading input timeout passed");
    check_plugin_stop()?;
    println!("formatter validation: plugin stop passed");
    check_plugin_restart()?;
    println!("formatter validation: plugin restart passed");
    Ok(())
}

fn check_manual_input_delivery() -> Result<()> {
    let settings = Settings {
        timeout_ms: SLOW_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start(
        "observe-manual",
        &fixture::small_source(),
        settings,
        Rustfmt::Shim { capture: true },
    )?;
    let script = script_of(&run);
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let pid = match shim::wait_started(&script, &[], START_TIMEOUT) {
        Ok(pid) => pid,
        Err(error) => {
            run.session.settle(Duration::from_millis(100))?;
            let last = run.session.last()?;
            return Err(error.context(format!("screen:\n{}", last.screen_text())));
        }
    };
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "manual format saved before starting the formatter"
    );
    fixture::wait_for_capture(&run.app, fixture::SMALL_SOURCE)?;
    ensure!(
        screen::has_normal_mode(run.session.last()?),
        "manual format did not return to normal mode"
    );
    let sent = run.session.send(fixture::EDIT_ACTION)?;
    shim::wait_dead(sent, pid, KILL_TIMEOUT)?;
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "cancelled manual format changed the file"
    );
    finish_without_timeout(run, started)
}

fn check_after_save_input_delivery() -> Result<()> {
    let settings = Settings {
        after_save: true,
        timeout_ms: SLOW_TIMEOUT_MS,
    };
    let mut run = Running::start(
        "observe-save",
        &fixture::small_source(),
        settings,
        Rustfmt::Shim { capture: true },
    )?;
    let script = script_of(&run);
    let started = run.session.send(fixture::SAVE_COMMAND)?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "after-save formatter started before the file was saved"
    );
    fixture::wait_for_capture(&run.app, fixture::SMALL_SOURCE)?;
    let sent = run.session.send(fixture::EDIT_ACTION)?;
    shim::wait_dead(sent, pid, KILL_TIMEOUT)?;
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "cancelled after-save format changed the saved file"
    );
    finish_without_timeout(run, started)
}

fn check_timeout() -> Result<()> {
    let settings = Settings {
        timeout_ms: 100,
        ..Settings::default()
    };
    let mut run = Running::start(
        "timeout",
        &fixture::small_source(),
        settings,
        Rustfmt::Shim { capture: false },
    )?;
    let script = script_of(&run);
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    run.wait_until(started, "formatter timeout message", |frame| {
        frame.contains(fixture::TIMEOUT_100_MESSAGE)
    })?;
    shim::wait_dead(Instant::now(), pid, KILL_TIMEOUT)?;
    ensure!(!shim::is_alive(pid), "timed-out formatter process survived");
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "timed-out format changed the file"
    );
    let last = run.session.last()?;
    ensure!(
        last.contains(fixture::SMALL_ORIGINAL_LINE),
        "timed-out format changed the buffer\n{}",
        last.screen_text()
    );
    shim::ensure_clear(&script)?;
    run.quit()
}

fn check_nonreading_input() -> Result<()> {
    let settings = Settings {
        timeout_ms: NON_READ_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start(
        "non-reading",
        &fixture::large_source(),
        settings,
        Rustfmt::Shim { capture: false },
    )?;
    let script = script_of(&run);
    let workspace = run.sample.parent().context("sample path has no parent")?;
    shim::set_mode(workspace, shim::NO_READ_MODE)?;
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    shim::wait_ready(&script, START_TIMEOUT)?;
    let frame = run.wait_until(started, "non-reading formatter timeout", |frame| {
        frame.contains(fixture::TIMEOUT_100_MESSAGE)
    })?;
    ensure!(
        frame.at.duration_since(started) < INVOCATION_BUDGET,
        "non-reading formatter delayed the deadline past the invocation budget"
    );
    shim::wait_dead(Instant::now(), pid, KILL_TIMEOUT)?;
    ensure!(
        run.disk()? == fixture::large_source(),
        "non-reading format changed the file"
    );
    ensure!(
        screen::has_normal_mode(&frame) && frame.contains(fixture::LARGE_FIRST_LINE),
        "non-reading timeout changed the buffer\n{}",
        frame.screen_text()
    );
    shim::ensure_clear(&script)?;
    println!(
        "formatter validation: non-reading write survived timeout in {:.3}ms",
        crate::metrics::millis(frame.at.duration_since(started))
    );
    run.quit()
}

fn check_plugin_stop() -> Result<()> {
    let mut run = start_slow("stop")?;
    let script = script_of(&run);
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    shim::wait_ready(&script, START_TIMEOUT)?;
    let sent = run.session.send(fixture::DISABLE_COMMAND)?;
    shim::wait_dead(sent, pid, KILL_TIMEOUT)?;
    finish_without_timeout(run, started)
}

fn check_plugin_restart() -> Result<()> {
    let mut run = start_slow("restart")?;
    let script = script_of(&run);
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let pid = shim::wait_started(&script, &[], START_TIMEOUT)?;
    shim::wait_ready(&script, START_TIMEOUT)?;
    let sent = run.session.send(fixture::RESTART_COMMAND)?;
    shim::wait_dead(sent, pid, KILL_TIMEOUT)?;
    measure::poll_plugin_ready(&mut run.session, PLUGIN_NAME)?;
    finish_without_timeout(run, started)
}

fn start_slow(tag: &str) -> Result<Running> {
    let settings = Settings {
        timeout_ms: RESTART_TIMEOUT_MS,
        ..Settings::default()
    };
    Running::start(
        tag,
        &fixture::small_source(),
        settings,
        Rustfmt::Shim { capture: false },
    )
}

fn finish_without_timeout(mut run: Running, started: Instant) -> Result<()> {
    let until = started + Duration::from_millis(SLOW_TIMEOUT_MS) + RESTART_SETTLE;
    let script = script_of(&run);
    run.observe_no_timeout(until)?;
    shim::ensure_clear(&script)?;
    run.quit()
}

fn script_of(run: &Running) -> PathBuf {
    run.shim_script()
        .expect("observation cases install a formatter shim")
        .to_path_buf()
}
