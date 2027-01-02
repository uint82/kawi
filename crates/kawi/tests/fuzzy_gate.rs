#![cfg(target_os = "linux")]

#[path = "fuzzy_gate/corpus.rs"]
mod corpus;
#[path = "fuzzy_gate/fixture_text.rs"]
mod fixture_text;
#[path = "fuzzy_gate/formatter.rs"]
mod formatter;
#[path = "fuzzy_gate/git_gutter.rs"]
mod git_gutter;
#[path = "fuzzy_gate/key_samples.rs"]
mod key_samples;
#[path = "fuzzy_gate/keymap_edit.rs"]
mod keymap_edit;
#[path = "fuzzy_gate/keypress.rs"]
mod keypress;
#[path = "fuzzy_gate/markers.rs"]
mod markers;
#[path = "fuzzy_gate/measure.rs"]
mod measure;
#[path = "fuzzy_gate/metrics.rs"]
mod metrics;
#[path = "fuzzy_gate/pacing.rs"]
mod pacing;
#[path = "fuzzy_gate/plugin_measure.rs"]
mod plugin_measure;
#[path = "fuzzy_gate/screen.rs"]
mod screen;
#[path = "fuzzy_gate/session.rs"]
mod session;
#[path = "fuzzy_gate/stale.rs"]
mod stale;
#[path = "fuzzy_gate/surround.rs"]
mod surround;
#[path = "fuzzy_gate/workload_results.rs"]
mod workload_results;

use std::time::Duration;

use anyhow::{ensure, Context, Result};

use corpus::{Corpus, IsolatedApp};
use metrics::{MemoryStats, RunMetrics};
use session::Session;

const RUNS: usize = 3;
const RELEASE_ONLY: &str = "fuzzy gate must run in release mode";
const KEYMAP_SPIKE_RELEASE_ONLY: &str = "keymap edit spike must run in release mode";
const SURROUND_GATE_RELEASE_ONLY: &str = "surround gate must run in release mode";
const GIT_GUTTER_GATE_RELEASE_ONLY: &str = "git gutter gate must run in release mode";
const MARKERS_GATE_RELEASE_ONLY: &str = "markers gate must run in release mode";
const FORMATTER_GATE_RELEASE_ONLY: &str = "formatter gate must run in release mode";
const FORMATTER_VALIDATION_RELEASE_ONLY: &str = "formatter validation must run in release mode";

#[test]
#[ignore]
fn fuzzy_gate_meets_forcing_wave_limits_on_warm_cache() {
    if cfg!(debug_assertions) {
        panic!("{RELEASE_ONLY}");
    }
    if let Err(error) = run_gate() {
        panic!("fuzzy gate failed: {error:#}");
    }
}

#[test]
#[ignore]
fn keymap_plugin_edit_latency_spike() {
    if cfg!(debug_assertions) {
        panic!("{KEYMAP_SPIKE_RELEASE_ONLY}");
    }
    if let Err(error) = keymap_edit::run_spike() {
        panic!("keymap edit spike failed: {error:#}");
    }
}

#[test]
#[ignore]
fn surround_gate_meets_forcing_wave_limits() {
    if cfg!(debug_assertions) {
        panic!("{SURROUND_GATE_RELEASE_ONLY}");
    }
    if let Err(error) = surround::run_gate() {
        panic!("surround gate failed: {error:#}");
    }
}

#[test]
#[ignore]
fn git_gutter_gate_meets_forcing_wave_limits() {
    if cfg!(debug_assertions) {
        panic!("{GIT_GUTTER_GATE_RELEASE_ONLY}");
    }
    if let Err(error) = git_gutter::run_gate() {
        panic!("git gutter gate failed: {error:#}");
    }
}

#[test]
#[ignore]
fn markers_gate_meets_forcing_wave_limits() {
    if cfg!(debug_assertions) {
        panic!("{MARKERS_GATE_RELEASE_ONLY}");
    }
    if let Err(error) = markers::run_gate() {
        panic!("markers gate failed: {error:#}");
    }
}

fn run_gate() -> Result<()> {
    let corpus = corpus::prepare().context("prepare corpus")?;
    let files = corpus::warm_cache(&corpus).context("warm corpus cache")?;
    ensure!(
        files == corpus::FILE_COUNT,
        "corpus has {files} files, expected {}; remove /tmp/kawi-fuzzy-100k.ready and rerun",
        corpus::FILE_COUNT
    );
    let mut runs = Vec::with_capacity(RUNS);
    for index in 0..RUNS {
        let baseline = measure_baseline(&corpus, index)
            .with_context(|| format!("baseline run {}", index + 1))?;
        let plugin =
            measure_plugin(&corpus, index).with_context(|| format!("plugin run {}", index + 1))?;
        let run = RunMetrics {
            command_first: plugin.command_first,
            keypress_first: plugin.keypress_first,
            plugin_nav_p99: plugin.nav_p99,
            baseline_nav_p99: baseline.nav_p99,
            added_nav_p99: plugin.nav_p99.saturating_sub(baseline.nav_p99),
            plugin_query_p99: plugin.query_p99,
            baseline_edit_p99: baseline.edit_p99,
            added_query_p99: plugin.query_p99.saturating_sub(baseline.edit_p99),
            stale_cancel: plugin.stale_cancel,
            memory: plugin.memory,
        };
        run.print(&format!("run {}", index + 1));
        runs.push(run);
    }
    let worst = RunMetrics::worst(&runs);
    worst.print(&format!("worst of {RUNS}"));
    worst.assert_limits();
    Ok(())
}

fn measure_baseline(corpus: &Corpus, index: usize) -> Result<BaselineRun> {
    let app = IsolatedApp::new(&format!("baseline-{index}"))?;
    let command = app.command(&corpus.sample);
    let mut session = Session::spawn(command)?;
    measure::await_startup(&mut session)?;
    let mut nav = keypress::baseline_navigation_samples(&mut session, metrics::KEY_SAMPLES)?;
    let nav_p99 = metrics::p99(&mut nav);
    let mut edit = keypress::baseline_edit_samples(&mut session, metrics::KEY_SAMPLES)?;
    let edit_p99 = metrics::p99(&mut edit);
    measure::quit(&mut session)?;
    Ok(BaselineRun { nav_p99, edit_p99 })
}

fn measure_plugin(corpus: &Corpus, index: usize) -> Result<PluginRun> {
    let app = IsolatedApp::new(&format!("plugin-{index}"))?;
    app.install_fuzzy_finder()?;
    let report_path = app.memory_report_path();
    let command = app.reported_command(&corpus.sample, &report_path);
    let mut session = Session::spawn(command)?;
    measure::await_startup(&mut session)?;
    measure::poll_plugin_ready(&mut session, "fuzzy-finder")?;
    measure::warm_up(&mut session)?;

    let command_first = measure::measure_command_first(&mut session)?;
    measure::close_overlay(&mut session)?;
    let keypress_first = measure::measure_shortcut_first(&mut session)?;
    measure::wait_listing_complete(&mut session)?;
    let mut nav = keypress::plugin_navigation_samples(&mut session, metrics::KEY_SAMPLES)?;
    let nav_p99 = metrics::p99(&mut nav);
    let mut query = keypress::plugin_query_samples(&mut session, metrics::KEY_SAMPLES)?;
    let query_p99 = metrics::p99(&mut query);
    measure::wait_listing_complete(&mut session)?;
    let stale_cancel = stale::measure_stale_cancel(&mut session)?;
    measure::close_overlay(&mut session)?;
    measure::quit(&mut session)?;
    let memory = metrics::read_memory_report(&report_path, "fuzzy-finder")?;
    Ok(PluginRun {
        command_first,
        keypress_first,
        nav_p99,
        query_p99,
        stale_cancel,
        memory,
    })
}

struct BaselineRun {
    nav_p99: Duration,
    edit_p99: Duration,
}

struct PluginRun {
    command_first: Duration,
    keypress_first: Duration,
    nav_p99: Duration,
    query_p99: Duration,
    stale_cancel: Duration,
    memory: MemoryStats,
}

#[test]
#[ignore]
fn formatter_gate_meets_forcing_wave_limits() {
    if cfg!(debug_assertions) {
        panic!("{FORMATTER_GATE_RELEASE_ONLY}");
    }
    if let Err(error) = formatter::run_gate() {
        panic!("formatter gate failed: {error:#}");
    }
}

#[test]
#[ignore]
fn formatter_real_editor_validation() {
    if cfg!(debug_assertions) {
        panic!("{FORMATTER_VALIDATION_RELEASE_ONLY}");
    }
    if let Err(error) = formatter::run_validation() {
        panic!("formatter validation failed: {error:#}");
    }
}
