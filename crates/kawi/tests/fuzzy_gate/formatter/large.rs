use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use super::fixture;
use super::shim;
use super::support::{Running, Rustfmt, Settings};
use crate::corpus::SAMPLE_FIRST_LINE;
use crate::metrics::millis;
use crate::screen;

const LARGE_TIMEOUT_MS: u64 = 4000;
const DEFAULT_TIMEOUT_MS: u64 = 1000;
const APPLY_TIMEOUT: Duration = Duration::from_secs(10);
const RUSTFMT_EXIT_TIMEOUT: Duration = Duration::from_secs(10);
const CHILD_POLL: Duration = Duration::from_millis(1);

pub fn run() -> Result<()> {
    check_large_format()?;
    check_default_deadline()?;
    Ok(())
}

fn check_large_format() -> Result<()> {
    let source = fixture::large_source();
    let settings = Settings {
        timeout_ms: LARGE_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start("large", &source, settings, Rustfmt::Real)?;
    let kawi_pid = run
        .session
        .process_id()
        .context("kawi process id is unavailable")?;
    let (sender, receiver) = mpsc::channel();
    let monitor = thread::spawn(move || {
        let _ = sender.send(wait_rustfmt_exit(kawi_pid, RUSTFMT_EXIT_TIMEOUT));
    });
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let frame = run.wait_until(started, "1 MiB formatted screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::LARGE_FORMATTED_FIRST_LINE)
    })?;
    let exited = receiver
        .recv_timeout(APPLY_TIMEOUT)
        .context("rustfmt exit monitor timed out")??;
    monitor
        .join()
        .map_err(|_| anyhow::anyhow!("rustfmt exit monitor panicked"))?;
    let total = frame.at.duration_since(started);
    let apply = frame.at.saturating_duration_since(exited);
    ensure!(
        total < Duration::from_millis(LARGE_TIMEOUT_MS),
        "1 MiB format took {:.3}ms, configured deadline {LARGE_TIMEOUT_MS}ms",
        millis(total)
    );
    ensure!(
        run.disk()? == source,
        "manual 1 MiB format changed the file without saving"
    );
    save_large(&mut run, &source)?;
    undo_large(&mut run, &source)?;
    println!(
        "formatter validation: 1 MiB format completed in {:.3}ms (rustfmt exit to applied screen {:.3}ms)",
        millis(total),
        millis(apply)
    );
    run.quit()
}

fn save_large(run: &mut Running, original: &str) -> Result<()> {
    let sent = run.session.send(fixture::SAVE_COMMAND)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let formatted = loop {
        let text = run.disk()?;
        if text != original {
            break text;
        }
        ensure!(
            Instant::now() < deadline,
            "timed out waiting for the 1 MiB formatted save"
        );
        thread::sleep(Duration::from_millis(10));
    };
    ensure!(
        formatted.starts_with(&large_prefix()),
        "saved 1 MiB result does not start with formatted output"
    );
    run.wait_until(sent, "1 MiB saved screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::LARGE_FORMATTED_FIRST_LINE)
    })?;
    Ok(())
}

fn undo_large(run: &mut Running, original: &str) -> Result<()> {
    let sent = run.session.send(fixture::UNDO_COMMAND)?;
    run.wait_until(sent, "1 MiB undo screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::LARGE_FIRST_LINE)
    })?;
    let save = run.session.send(fixture::SAVE_COMMAND)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if run.disk()? == original {
            break;
        }
        ensure!(
            Instant::now() < deadline,
            "one undo did not restore the original 1 MiB file"
        );
        thread::sleep(Duration::from_millis(10));
    }
    run.wait_until(save, "1 MiB restored save", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::LARGE_FIRST_LINE)
    })?;
    Ok(())
}

fn check_default_deadline() -> Result<()> {
    let source = fixture::large_source();
    let settings = Settings::default();
    let mut run = Running::start("large-default", &source, settings, Rustfmt::Real)?;
    let timeout = format!("Formatter: rustfmt timed out after {DEFAULT_TIMEOUT_MS} ms");
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    let frame = run
        .session
        .wait_until(APPLY_TIMEOUT, "default-deadline outcome", |frame| {
            frame.at >= started
                && (frame.contains(&timeout)
                    || (screen::has_normal_mode(frame)
                        && frame.contains(fixture::LARGE_FORMATTED_FIRST_LINE)))
        })?;
    ensure!(
        run.disk()? == source,
        "default-deadline format changed the file without saving"
    );
    if frame.contains(&timeout) {
        ensure!(
            screen::has_normal_mode(&frame) && frame.contains(fixture::LARGE_FIRST_LINE),
            "default-deadline timeout changed the buffer\n{}",
            frame.screen_text()
        );
        let pid = run
            .session
            .process_id()
            .context("kawi process id is unavailable")?;
        wait_no_rustfmt(pid, Duration::from_secs(2))?;
        println!("formatter validation: default deadline reported timeout");
    } else {
        println!("formatter validation: default deadline finished and applied");
    }
    run.quit()
}

fn large_prefix() -> String {
    format!(
        "// {SAMPLE_FIRST_LINE}\n{}\n",
        fixture::LARGE_FORMATTED_FIRST_LINE
    )
}

fn wait_rustfmt_exit(parent: u32, timeout: Duration) -> Result<Instant> {
    let deadline = Instant::now() + timeout;
    let mut seen = None;
    loop {
        let children = child_pids(parent);
        if let Some(pid) = seen {
            if !children.contains(&pid) || !shim::is_alive(pid) {
                return Ok(Instant::now());
            }
        } else if let Some(pid) = children.into_iter().find(|pid| is_rustfmt(*pid)) {
            seen = Some(pid);
        }
        ensure!(
            Instant::now() < deadline,
            "rustfmt did not exit within {timeout:?}"
        );
        thread::sleep(CHILD_POLL);
    }
}

fn wait_no_rustfmt(parent: u32, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if !child_pids(parent).into_iter().any(is_rustfmt) {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "rustfmt survived the default deadline timeout"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn child_pids(parent: u32) -> Vec<u32> {
    let path = format!("/proc/{parent}/task/{parent}/children");
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .collect()
}

fn is_rustfmt(pid: u32) -> bool {
    let Ok(name) = fs::read_to_string(format!("/proc/{pid}/comm")) else {
        return false;
    };
    name.trim() == "rustfmt"
}
