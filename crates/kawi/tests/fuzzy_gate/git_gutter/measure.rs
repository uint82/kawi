use std::thread;
use std::time::Duration;

use anyhow::{ensure, Result};

use super::fixture;
use super::keys::{self, SignEvidence, TimedSamples};
use super::workload::Workload;
use super::SAMPLES;
use crate::corpus::IsolatedApp;
use crate::measure;
use crate::metrics::{self, MemoryStats};
use crate::session::Session;

const PLUGIN_NAME: &str = "git-gutter";
const INITIAL_REFRESH_WAIT: Duration = Duration::from_millis(500);
const SETTLE_QUIET: Duration = Duration::from_millis(80);

pub struct PluginMeasurement {
    pub p99: Duration,
    pub memory: MemoryStats,
}

pub fn measure_baseline(workload: Workload, run: usize) -> Result<Duration> {
    let app = IsolatedApp::new(&format!("git-gutter-{}-baseline-{run}", workload.label()))?;
    let sample = fixture::prepare(&app, workload)?;
    let mut session = Session::spawn(fixture::command(&app, &sample, None))?;
    let TimedSamples {
        mut latencies,
        signs,
    } = execute(workload, &mut session, false)?;
    measure::quit(&mut session)?;
    validate_evidence(workload, false, &signs)?;
    Ok(metrics::p99(&mut latencies))
}

pub fn measure_plugin(workload: Workload, run: usize) -> Result<PluginMeasurement> {
    let app = IsolatedApp::new(&format!("git-gutter-{}-plugin-{run}", workload.label()))?;
    let sample = fixture::prepare(&app, workload)?;
    app.install_example(PLUGIN_NAME)?;
    let report_path = app.memory_report_path();
    let mut session = Session::spawn(fixture::command(&app, &sample, Some(&report_path)))?;
    let TimedSamples {
        mut latencies,
        signs,
    } = execute(workload, &mut session, true)?;
    measure::quit(&mut session)?;
    validate_evidence(workload, true, &signs)?;
    let memory = metrics::read_memory_report(&report_path, PLUGIN_NAME)?;
    ensure!(
        memory.job_bytes > 0,
        "{PLUGIN_NAME} reported no background job memory during the {} workload",
        workload.label()
    );
    Ok(PluginMeasurement {
        p99: metrics::p99(&mut latencies),
        memory,
    })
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
