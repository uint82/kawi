use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{ensure, Result};
use portable_pty::CommandBuilder;

use super::fixture;
use super::keys;
use super::workload::Workload;
use super::PLUGIN_NAME;
use crate::corpus::IsolatedApp;
use crate::key_samples::{SignEvidence, TimedSamples};
use crate::measure;
use crate::metrics::MemoryStats;
use crate::plugin_measure::{self, PluginGate, PluginMeasurement};
use crate::session::Session;

const SETTLE_QUIET: Duration = Duration::from_millis(80);
const SCAN_TIMEOUT: Duration = Duration::from_secs(5);
const SCAN_COMMAND: &[u8] = b":markers.scan\r";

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
        fixture::install_baseline(app)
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
            memory.guest_bytes > 0,
            "{PLUGIN_NAME} reported no guest memory during the {} workload",
            workload.label()
        );
        Ok(())
    }
}

fn execute(workload: Workload, session: &mut Session, plugin: bool) -> Result<TimedSamples> {
    measure::await_startup(session)?;
    if plugin {
        measure::poll_plugin_ready(session, PLUGIN_NAME)?;
        scan_editing_fixture(workload, session)?;
    }
    match workload {
        Workload::Editing => keys::editing_samples(session, super::SAMPLES),
        Workload::LargeBuffer => {
            keys::start_large_refresh(session)?;
            keys::navigation_samples(session, super::SAMPLES)
        }
    }
}

fn scan_editing_fixture(workload: Workload, session: &mut Session) -> Result<()> {
    if workload != Workload::Editing {
        return Ok(());
    }
    session.send(SCAN_COMMAND)?;
    session.wait_until(SCAN_TIMEOUT, "markers editing scan", keys::has_todo_sign)?;
    session.settle(SETTLE_QUIET)
}

fn validate_evidence(workload: Workload, plugin: bool, signs: &SignEvidence) -> Result<()> {
    if plugin {
        ensure!(
            signs.saw_sign,
            "markers showed no todo sign during the {} workload",
            workload.label()
        );
    } else {
        ensure!(
            !signs.saw_sign,
            "baseline showed a todo sign during the {} workload",
            workload.label()
        );
    }
    Ok(())
}
