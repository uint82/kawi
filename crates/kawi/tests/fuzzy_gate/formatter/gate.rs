use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use portable_pty::CommandBuilder;

use super::fixture;
use super::shim;
use crate::corpus::IsolatedApp;
use crate::key_samples::{NavigationSpec, SignEvidence, TimedSamples};
use crate::measure;
use crate::metrics::{MemoryStats, KEY_SAMPLES};
use crate::plugin_measure::{self, PluginGate, PluginMeasurement};
use crate::screen;
use crate::session::Session;

const PLUGIN_NAME: &str = fixture::PLUGIN_NAME;
const BATCH_SAMPLES: usize = 100;
const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
const JOB_TIMEOUT_MS: u64 = 4000;
const START_TIMEOUT: Duration = Duration::from_secs(5);
const APPLY_TIMEOUT: Duration = Duration::from_secs(10);
const KILL_TIMEOUT: Duration = Duration::from_secs(1);
const SETTLE: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug)]
pub enum Workload {
    InFlight,
}

impl Workload {
    pub fn label(self) -> &'static str {
        "in-flight"
    }
}

struct Gate {
    script: Mutex<Option<PathBuf>>,
}

impl Gate {
    fn new() -> Self {
        Self {
            script: Mutex::new(None),
        }
    }

    fn remember_script(&self, app: &IsolatedApp) -> Result<()> {
        let script = shim::script_path(&fixture::shim_dir(app));
        let mut slot = self
            .script
            .lock()
            .map_err(|_| anyhow::anyhow!("formatter gate shim lock poisoned"))?;
        *slot = Some(script);
        Ok(())
    }

    fn script(&self) -> Result<PathBuf> {
        let slot = self
            .script
            .lock()
            .map_err(|_| anyhow::anyhow!("formatter gate shim lock poisoned"))?;
        slot.clone()
            .context("formatter gate shim script is missing")
    }
}

pub fn measure_baseline(workload: Workload, run: usize) -> Result<Duration> {
    plugin_measure::measure_baseline(&Gate::new(), workload, run)
}

pub fn measure_plugin(workload: Workload, run: usize) -> Result<PluginMeasurement> {
    plugin_measure::measure_plugin(&Gate::new(), workload, run)
}

impl PluginGate for Gate {
    type Workload = Workload;

    fn plugin_name(&self) -> &'static str {
        PLUGIN_NAME
    }

    fn label(&self, workload: Workload) -> &'static str {
        workload.label()
    }

    fn prepare(&self, _app: &IsolatedApp, _workload: Workload) -> Result<PathBuf> {
        let workspace = fixture::gate_workspace();
        let _ = fs::remove_dir_all(&workspace);
        fixture::prepare(&workspace, &fixture::large_source())
    }

    fn install_plugin(&self, app: &IsolatedApp) -> Result<()> {
        app.install_example(PLUGIN_NAME)?;
        fixture::write_settings(app, false, JOB_TIMEOUT_MS)?;
        shim::install(app, &fixture::gate_workspace(), false)?;
        self.remember_script(app)
    }

    fn command(&self, app: &IsolatedApp, sample: &Path, report: Option<&Path>) -> CommandBuilder {
        let dir = fixture::shim_dir(app);
        fixture::command(app, sample, report, Some(&dir))
    }

    fn execute(
        &self,
        _workload: Workload,
        session: &mut Session,
        plugin: bool,
    ) -> Result<TimedSamples> {
        measure::await_startup(session)?;
        if plugin {
            measure::poll_plugin_ready(session, PLUGIN_NAME)?;
            execute_plugin(session, &self.script()?)
        } else {
            execute_baseline(session)
        }
    }

    fn validate_evidence(
        &self,
        _workload: Workload,
        _plugin: bool,
        signs: &SignEvidence,
    ) -> Result<()> {
        ensure!(
            !signs.saw_sign,
            "formatter gate unexpectedly reported a sign"
        );
        Ok(())
    }

    fn check_memory(&self, _workload: Workload, memory: MemoryStats) -> Result<()> {
        ensure!(
            memory.job_bytes >= MAX_OUTPUT_BYTES,
            "formatter job peak {} bytes did not include the {MAX_OUTPUT_BYTES}-byte output workload",
            memory.job_bytes
        );
        Ok(())
    }
}

fn execute_baseline(session: &mut Session) -> Result<TimedSamples> {
    let mut latencies = Vec::with_capacity(KEY_SAMPLES);
    for _ in 0..sample_batches() {
        let batch = navigation(session, BATCH_SAMPLES)?;
        latencies.extend(batch.latencies);
    }
    Ok(TimedSamples {
        latencies,
        signs: SignEvidence::default(),
    })
}

fn execute_plugin(session: &mut Session, script: &Path) -> Result<TimedSamples> {
    let workspace = fixture::gate_workspace();
    let _fifo = shim::open_fifo(&workspace)?;
    shim::ensure_clear(script)?;
    let mut latencies = Vec::with_capacity(KEY_SAMPLES);
    let mut active = None;
    for _ in 0..sample_batches() {
        let previous = active.into_iter().collect::<Vec<_>>();
        let pid = start_format(session, script, &previous)?;
        let batch = navigation(session, BATCH_SAMPLES)?;
        ensure!(
            shim::is_alive(pid),
            "formatter shim pid {pid} was not alive through its key sample batch"
        );
        latencies.extend(batch.latencies);
        active = Some(pid);
    }
    run_output_workload(session, &workspace, script, active.unwrap_or_default())?;
    Ok(TimedSamples {
        latencies,
        signs: SignEvidence::default(),
    })
}

fn start_format(session: &mut Session, script: &Path, previous: &[u32]) -> Result<u32> {
    shim::clear_ready(script)?;
    session
        .send(fixture::FORMAT_COMMAND)
        .context("failed to request manual format")?;
    let pid = shim::wait_started(script, previous, START_TIMEOUT)?;
    for old in previous {
        shim::wait_dead(Instant::now(), *old, KILL_TIMEOUT)?;
    }
    shim::wait_ready(script, START_TIMEOUT)?;
    session.settle(SETTLE)?;
    let last = session.last()?;
    ensure!(
        screen::has_normal_mode(last) && last.contains(fixture::LARGE_FIRST_LINE),
        "formatter command did not return to normal mode before key sampling\n{}",
        last.screen_text()
    );
    ensure!(
        shim::is_alive(pid),
        "formatter job exited before key sampling"
    );
    Ok(pid)
}

fn run_output_workload(
    session: &mut Session,
    workspace: &Path,
    script: &Path,
    previous: u32,
) -> Result<()> {
    shim::set_mode(workspace, shim::OUTPUT_MODE)?;
    shim::clear_ready(script)?;
    let sent = session
        .send(fixture::FORMAT_COMMAND)
        .context("failed to request max-output format")?;
    let pid = shim::wait_started(script, &[previous], START_TIMEOUT)?;
    shim::wait_dead(Instant::now(), previous, KILL_TIMEOUT)?;
    let frame = session.wait_until(APPLY_TIMEOUT, "8 MiB formatter output apply", |frame| {
        frame.at >= sent && !frame.contains(fixture::LARGE_FIRST_LINE)
    })?;
    ensure!(
        !frame.contains(fixture::TIMEOUT_MESSAGE),
        "max-output formatter job timed out before applying\n{}",
        frame.screen_text()
    );
    ensure!(
        !shim::is_alive(pid),
        "max-output formatter job was still running when its output applied"
    );
    Ok(())
}

fn navigation(session: &mut Session, count: usize) -> Result<TimedSamples> {
    crate::key_samples::navigation_samples(
        session,
        count,
        &NavigationSpec {
            expected_line: fixture::LARGE_FIRST_LINE,
            has_sign: |_| false,
        },
    )
}

fn sample_batches() -> usize {
    KEY_SAMPLES / BATCH_SAMPLES
}
