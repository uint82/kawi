use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use portable_pty::CommandBuilder;

use crate::corpus::IsolatedApp;
use crate::key_samples::{SignEvidence, TimedSamples};
use crate::measure;
use crate::metrics::{self, MemoryStats};
use crate::session::Session;

pub struct PluginMeasurement {
    pub p99: Duration,
    pub memory: MemoryStats,
}

pub trait PluginGate {
    type Workload: Copy;

    fn plugin_name(&self) -> &'static str;
    fn label(&self, workload: Self::Workload) -> &'static str;
    fn prepare(&self, app: &IsolatedApp, workload: Self::Workload) -> Result<PathBuf>;
    fn install_plugin(&self, app: &IsolatedApp) -> Result<()>;
    fn command(&self, app: &IsolatedApp, sample: &Path, report: Option<&Path>) -> CommandBuilder;
    fn execute(
        &self,
        workload: Self::Workload,
        session: &mut Session,
        plugin: bool,
    ) -> Result<TimedSamples>;
    fn validate_evidence(
        &self,
        workload: Self::Workload,
        plugin: bool,
        signs: &SignEvidence,
    ) -> Result<()>;
    fn check_memory(&self, workload: Self::Workload, memory: MemoryStats) -> Result<()>;
}

pub fn measure_baseline<G: PluginGate>(
    gate: &G,
    workload: G::Workload,
    run: usize,
) -> Result<Duration> {
    let app = IsolatedApp::new(&format!(
        "{}-{}-baseline-{run}",
        gate.plugin_name(),
        gate.label(workload)
    ))?;
    let sample = gate.prepare(&app, workload)?;
    let mut session = Session::spawn(gate.command(&app, &sample, None))?;
    let TimedSamples {
        mut latencies,
        signs,
    } = gate.execute(workload, &mut session, false)?;
    measure::quit(&mut session)?;
    gate.validate_evidence(workload, false, &signs)?;
    Ok(metrics::p99(&mut latencies))
}

pub fn measure_plugin<G: PluginGate>(
    gate: &G,
    workload: G::Workload,
    run: usize,
) -> Result<PluginMeasurement> {
    let app = IsolatedApp::new(&format!(
        "{}-{}-plugin-{run}",
        gate.plugin_name(),
        gate.label(workload)
    ))?;
    let sample = gate.prepare(&app, workload)?;
    gate.install_plugin(&app)?;
    let report_path = app.memory_report_path();
    let mut session = Session::spawn(gate.command(&app, &sample, Some(&report_path)))?;
    let TimedSamples {
        mut latencies,
        signs,
    } = gate.execute(workload, &mut session, true)?;
    measure::quit(&mut session)?;
    gate.validate_evidence(workload, true, &signs)?;
    let memory = metrics::read_memory_report(&report_path, gate.plugin_name())?;
    gate.check_memory(workload, memory)?;
    Ok(PluginMeasurement {
        p99: metrics::p99(&mut latencies),
        memory,
    })
}
