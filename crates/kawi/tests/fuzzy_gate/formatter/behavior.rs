use std::thread;
use std::time::Duration;

use anyhow::{ensure, Result};

use super::fixture;
use super::support::{Running, Rustfmt, Settings};
use crate::screen;

const SHORT_TIMEOUT_MS: u64 = 300;
const AFTER_SAVE_TIMEOUT_MS: u64 = 500;
const TIMEOUT_SETTLE: Duration = Duration::from_millis(200);
const NO_CHANGE_SETTLE: Duration = Duration::from_millis(100);

pub fn run() -> Result<()> {
    check_manual_undo_save()?;
    println!("formatter validation: manual format, undo, and save passed");
    check_after_save()?;
    println!("formatter validation: after-save and already-formatted save passed");
    check_parse_error()?;
    println!("formatter validation: parse error passed");
    check_missing_rustfmt()?;
    println!("formatter validation: missing rustfmt passed");
    Ok(())
}

fn check_manual_undo_save() -> Result<()> {
    let settings = Settings {
        timeout_ms: SHORT_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start("manual", &fixture::small_source(), settings, Rustfmt::Real)?;
    let started = run.session.send(fixture::FORMAT_COMMAND)?;
    run.wait_until(started, "manual formatted screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::SMALL_FORMATTED_LINE)
    })?;
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "manual format changed the file without saving"
    );
    save_and_wait(&mut run, fixture::SMALL_FORMATTED, "manual formatted save")?;
    let undo_sent = run.session.send(fixture::UNDO_COMMAND)?;
    run.wait_until(undo_sent, "manual undo screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::SMALL_ORIGINAL_LINE)
    })?;
    save_and_wait(&mut run, fixture::SMALL_SOURCE, "manual undo save")?;
    run.observe_no_timeout(started + Duration::from_millis(SHORT_TIMEOUT_MS) + TIMEOUT_SETTLE)?;
    run.quit()
}

fn check_after_save() -> Result<()> {
    let settings = Settings {
        after_save: true,
        timeout_ms: AFTER_SAVE_TIMEOUT_MS,
    };
    let mut run = Running::start(
        "after-save",
        &fixture::small_source(),
        settings,
        Rustfmt::Real,
    )?;
    let started = run.session.send(fixture::SAVE_COMMAND)?;
    run.wait_disk(fixture::SMALL_FORMATTED, "after-save formatted file")?;
    run.wait_until(started, "after-save formatted screen", |frame| {
        screen::has_normal_mode(frame) && frame.contains(fixture::SMALL_FORMATTED_LINE)
    })?;
    check_already_formatted_save(&mut run)?;
    run.observe_no_timeout(
        started + Duration::from_millis(AFTER_SAVE_TIMEOUT_MS) + TIMEOUT_SETTLE,
    )?;
    run.quit()
}

fn check_already_formatted_save(run: &mut Running) -> Result<()> {
    let sent = run.session.send(fixture::SAVE_COMMAND)?;
    run.wait_until(sent, "already-formatted save return", |frame| {
        frame.at >= sent
            && screen::has_normal_mode(frame)
            && frame.contains(fixture::SMALL_FORMATTED_LINE)
    })?;
    thread::sleep(NO_CHANGE_SETTLE);
    ensure!(
        run.disk()? == fixture::SMALL_FORMATTED,
        "saving an already-formatted buffer changed the file"
    );
    Ok(())
}

fn save_and_wait(run: &mut Running, expected: &str, what: &str) -> Result<()> {
    let sent = run.session.send(fixture::SAVE_COMMAND)?;
    run.wait_disk(expected, what)?;
    run.wait_until(sent, what, |frame| {
        frame.at >= sent
            && screen::has_normal_mode(frame)
            && frame.contains(expected.lines().last().unwrap_or(expected))
    })?;
    Ok(())
}

fn check_parse_error() -> Result<()> {
    let settings = Settings {
        timeout_ms: SHORT_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start(
        "parse-error",
        &fixture::parse_error_source(),
        settings,
        Rustfmt::Real,
    )?;
    let sent = run.session.send(fixture::FORMAT_COMMAND)?;
    run.wait_until(sent, "parse error message", |frame| {
        frame.contains(fixture::PARSE_ERROR_PREFIX)
    })?;
    ensure!(
        run.disk()? == fixture::PARSE_ERROR_SOURCE,
        "parse error changed the file"
    );
    let last = run.session.last()?;
    ensure!(
        last.contains("fn main( {"),
        "parse error changed the buffer\n{}",
        last.screen_text()
    );
    run.observe_no_timeout(sent + Duration::from_millis(SHORT_TIMEOUT_MS) + TIMEOUT_SETTLE)?;
    run.quit()
}

fn check_missing_rustfmt() -> Result<()> {
    let settings = Settings {
        timeout_ms: SHORT_TIMEOUT_MS,
        ..Settings::default()
    };
    let mut run = Running::start(
        "missing-rustfmt",
        &fixture::small_source(),
        settings,
        Rustfmt::Missing,
    )?;
    let sent = run.session.send(fixture::FORMAT_COMMAND)?;
    run.wait_until(sent, "missing rustfmt message", |frame| {
        frame.contains(fixture::SPAWN_MESSAGE)
    })?;
    ensure!(
        run.disk()? == fixture::SMALL_SOURCE,
        "missing rustfmt changed the file"
    );
    let last = run.session.last()?;
    ensure!(
        last.contains(fixture::SMALL_ORIGINAL_LINE),
        "missing rustfmt changed the buffer\n{}",
        last.screen_text()
    );
    run.observe_no_timeout(sent + Duration::from_millis(SHORT_TIMEOUT_MS) + TIMEOUT_SETTLE)?;
    run.quit()
}
