#[path = "markers/behavior.rs"]
mod behavior;
#[path = "markers/fixture.rs"]
mod fixture;
#[path = "markers/keys.rs"]
mod keys;
#[path = "markers/measure.rs"]
mod measure;
#[path = "markers/workload.rs"]
mod workload;

use anyhow::{Context, Result};

use crate::workload_results::{RunMetrics, WorkloadResult};
use workload::Workload;

const RUNS: usize = 3;
const SAMPLES: usize = crate::metrics::KEY_SAMPLES;
const PLUGIN_NAME: &str = "markers";
const MARKER_LINE: &str = "TODO: gate marker";
const DRAFT_MARKER_LINE: &str = "ODO: gate marker";

pub fn run_gate() -> Result<()> {
    behavior::verify().context("behavior verification")?;
    println!("markers gate: {SAMPLES} samples per workload per run");
    let mut runs = Vec::with_capacity(RUNS);
    for index in 0..RUNS {
        let editing = measure_workload(Workload::Editing, index)
            .with_context(|| format!("editing run {}", index + 1))?;
        let large_buffer = measure_workload(Workload::LargeBuffer, index)
            .with_context(|| format!("large-buffer run {}", index + 1))?;
        let run = RunMetrics::new(editing, large_buffer);
        run.print("editing", "large-buffer", &format!("run {}", index + 1));
        runs.push(run);
    }
    let worst = RunMetrics::worst(&runs);
    worst.print("editing", "large-buffer", &format!("worst of {RUNS}"));
    worst.assert_limits("editing", "large-buffer");
    Ok(())
}

fn measure_workload(workload: Workload, index: usize) -> Result<WorkloadResult> {
    let baseline = measure::measure_baseline(workload, index).context("baseline measurement")?;
    let plugin = measure::measure_plugin(workload, index).context("plugin measurement")?;
    Ok(WorkloadResult::new(plugin.p99, baseline, plugin.memory))
}
