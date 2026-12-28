#[path = "surround/measure.rs"]
mod measure;
#[path = "surround/results.rs"]
mod results;
#[path = "surround/workload.rs"]
mod workload;

use anyhow::{Context, Result};

use results::RunMetrics;
use workload::Workload;

const RUNS: usize = 3;
// 1,002 completes the final add/change/delete cycle and clears the 1,000-sample floor.
const SAMPLES: usize = 1_002;

pub fn run_gate() -> Result<()> {
    println!("surround gate: {SAMPLES} samples per workload per run");
    let mut runs = Workload::ALL.map(|_| Vec::with_capacity(RUNS));
    for index in 0..RUNS {
        for (slot, workload) in runs.iter_mut().zip(Workload::ALL) {
            let run = measure_workload(workload, index)
                .with_context(|| format!("{} run {}", workload.label(), index + 1))?;
            run.print(workload.label(), &format!("run {}", index + 1));
            slot.push(run);
        }
    }
    for (slot, workload) in runs.iter().zip(Workload::ALL) {
        let worst = RunMetrics::worst(slot);
        worst.print(workload.label(), &format!("worst of {RUNS}"));
        worst.assert_limits(workload.label());
    }
    Ok(())
}

fn measure_workload(workload: Workload, index: usize) -> Result<RunMetrics> {
    let baseline = measure::measure_baseline(workload, index).context("baseline measurement")?;
    let plugin = measure::measure_plugin(workload, index).context("plugin measurement")?;
    Ok(RunMetrics::new(plugin.p99, baseline, plugin.memory))
}
