#[path = "git_gutter/fixture.rs"]
mod fixture;
#[path = "git_gutter/keys.rs"]
mod keys;
#[path = "git_gutter/measure.rs"]
mod measure;
#[path = "git_gutter/pacing.rs"]
mod pacing;
#[path = "git_gutter/results.rs"]
mod results;
#[path = "git_gutter/workload.rs"]
mod workload;

use anyhow::{Context, Result};

use results::{RunMetrics, WorkloadResult};
use workload::Workload;

const RUNS: usize = 3;
const SAMPLES: usize = crate::metrics::KEY_SAMPLES;

pub fn run_gate() -> Result<()> {
    println!("git-gutter gate: {SAMPLES} samples per workload per run");
    let mut runs = Vec::with_capacity(RUNS);
    for index in 0..RUNS {
        let editing = measure_workload(Workload::Editing, index)
            .with_context(|| format!("editing run {}", index + 1))?;
        let in_flight = measure_workload(Workload::InFlight, index)
            .with_context(|| format!("in-flight run {}", index + 1))?;
        let run = RunMetrics::new(editing, in_flight);
        run.print(&format!("run {}", index + 1));
        runs.push(run);
    }
    let worst = RunMetrics::worst(&runs);
    worst.print(&format!("worst of {RUNS}"));
    worst.assert_limits();
    Ok(())
}

fn measure_workload(workload: Workload, index: usize) -> Result<WorkloadResult> {
    let baseline = measure::measure_baseline(workload, index).context("baseline measurement")?;
    let plugin = measure::measure_plugin(workload, index).context("plugin measurement")?;
    Ok(WorkloadResult::new(plugin.p99, baseline, plugin.memory))
}
