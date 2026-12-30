use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{ensure, Result};
use portable_pty::CommandBuilder;

use super::fixture;
use super::keys;
use super::workload::Workload;
use super::SAMPLES;
use crate::corpus::IsolatedApp;
use crate::key_samples::{SignEvidence, TimedSamples};
use crate::measure;
use crate::metrics::MemoryStats;
use crate::plugin_measure::{self, PluginGate, PluginMeasurement};
use crate::session::Session;

const PLUGIN_NAME: &str = "git-gutter";
const INITIAL_REFRESH_WAIT: Duration = Duration::from_millis(500);
const SETTLE_QUIET: Duration = Duration::from_millis(80);

struct Gate;

pub fn measure_baseline(workload: Workload, run: usize) -> Result<Duration> {
    plugin_measure::measure_baseline(&Gate, workload, run)
}

pub fn measure_plugin(workload: Workload, run: usize) -> Result<PluginMeasurement> {
    plugin_measure::measure_plugin(&Gate, workload, run)
}

impl PluginGate for Gate {
    type Workload = Workload;

    fn plugin_name(&self) -> &'static str {
        PLUGIN_NAME
    }

    fn label(&self, workload: Workload) -> &'static str {
        workload.label()
    }

    fn prepare(&self, app: &IsolatedApp, workload: Workload) -> Result<PathBuf> {
        fixture::prepare(app, workload)
    }

    fn install_plugin(&self, app: &IsolatedApp) -> Result<()> {
        app.install_example(PLUGIN_NAME)
    }

    fn command(&self, app: &IsolatedApp, sample: &Path, report: Option<&Path>) -> CommandBuilder {
        fixture::command(app, sample, report)
    }

    fn execute(
        &self,
        workload: Workload,
        session: &mut Session,
        plugin: bool,
    ) -> Result<TimedSamples> {
        execute(workload, session, plugin)
    }

    fn validate_evidence(
        &self,
        workload: Workload,
        plugin: bool,
        signs: &SignEvidence,
    ) -> Result<()> {
        validate_evidence(workload, plugin, signs)
    }

    fn check_memory(&self, workload: Workload, memory: MemoryStats) -> Result<()> {
        ensure!(
            memory.job_bytes > 0,
            "{PLUGIN_NAME} reported no background job memory during the {} workload",
            workload.label()
        );
        Ok(())
    }
}

fn execute(workload: Workload, session: &mut Session, plugin: bool) -> Result<TimedSamples> {
    measure::await_startup(session)?;
    if plugin {
        measure::poll_plugin_ready(session, PLUGIN_NAME)?;
        thread::sleep(INITIAL_REFRESH_WAIT);
        session.settle(SETTLE_QUIET)?;
    }
    match workload {
        Workload::Editing => keys::editing_samples(session, SAMPLES),
        Workload::InFlight => {
            keys::start_in_flight_refresh(session)?;
            keys::navigation_samples(session, SAMPLES)
        }
    }
}

fn validate_evidence(workload: Workload, plugin: bool, signs: &SignEvidence) -> Result<()> {
    if plugin {
        ensure!(
            signs.saw_sign,
            "git-gutter showed no changed-line sign during the {} workload",
            workload.label()
        );
        if workload == Workload::InFlight {
            ensure!(
                signs.saw_copy_stall,
                "no timed navigation key suffered a host copy stall before the first git-gutter sign during the in-flight workload"
            );
        }
    } else {
        ensure!(
            !signs.saw_sign,
            "baseline showed a git-gutter sign with git_signs disabled during the {} workload",
            workload.label()
        );
    }
    Ok(())
}
