#[path = "formatter/behavior.rs"]
mod behavior;
#[path = "formatter/cancel.rs"]
mod cancel;
#[path = "formatter/fixture.rs"]
mod fixture;
#[path = "formatter/gate.rs"]
mod gate;
#[path = "formatter/large.rs"]
mod large;
#[path = "formatter/observation.rs"]
mod observation;
#[path = "formatter/shim.rs"]
mod shim;
#[path = "formatter/support.rs"]
mod support;
#[path = "formatter/validation.rs"]
mod validation;

use std::fs;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::metrics::{self, MemoryStats};
use cancel::CancelMetrics;
use gate::Workload;

const RUNS: usize = 3;

struct GateRun {
    plugin_nav_p99: Duration,
    baseline_nav_p99: Duration,
    added_nav_p99: Duration,
    cancel: CancelMetrics,
    memory: MemoryStats,
}

impl GateRun {
    fn new(
        plugin_nav_p99: Duration,
        baseline_nav_p99: Duration,
        cancel: CancelMetrics,
        memory: MemoryStats,
    ) -> Self {
        Self {
            plugin_nav_p99,
            baseline_nav_p99,
            added_nav_p99: plugin_nav_p99.saturating_sub(baseline_nav_p99),
            cancel,
            memory,
        }
    }

    fn worst(runs: &[Self]) -> Self {
        Self {
            plugin_nav_p99: max(runs, |run| run.plugin_nav_p99),
            baseline_nav_p99: max(runs, |run| run.baseline_nav_p99),
            added_nav_p99: max(runs, |run| run.added_nav_p99),
            cancel: CancelMetrics {
                edit: max(runs, |run| run.cancel.edit),
                close: max(runs, |run| run.cancel.close),
                switch: max(runs, |run| run.cancel.switch),
                replace: max(runs, |run| run.cancel.replace),
            },
            memory: runs
                .iter()
                .map(|run| run.memory)
                .max_by_key(|memory| memory.total_bytes())
                .expect("at least one run"),
        }
    }

    fn print(&self, label: &str) {
        println!(
            "{label}: in_flight_plugin_p99={:.3}ms in_flight_baseline_p99={:.3}ms in_flight_added_p99={:.3}ms cancel_edit={:.3}ms cancel_close={:.3}ms cancel_switch={:.3}ms cancel_replace={:.3}ms memory={} bytes ({:.2} MiB; guest={} job={} event={} overlay={})",
            metrics::millis(self.plugin_nav_p99),
            metrics::millis(self.baseline_nav_p99),
            metrics::millis(self.added_nav_p99),
            metrics::millis(self.cancel.edit),
            metrics::millis(self.cancel.close),
            metrics::millis(self.cancel.switch),
            metrics::millis(self.cancel.replace),
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            self.memory.guest_bytes,
            self.memory.job_bytes,
            self.memory.event_bytes,
            self.memory.overlay_bytes,
        );
    }

    fn assert_limits(&self) -> Result<()> {
        assert!(
            self.added_nav_p99 <= metrics::KEY_ADDED_LIMIT,
            "in-flight added p99 was {:.3}ms (plugin {:.3}ms, baseline {:.3}ms), limit {:.3}ms",
            metrics::millis(self.added_nav_p99),
            metrics::millis(self.plugin_nav_p99),
            metrics::millis(self.baseline_nav_p99),
            metrics::millis(metrics::KEY_ADDED_LIMIT)
        );
        self.cancel.assert_within_limit()?;
        assert!(
            self.memory.total_bytes() < metrics::MEMORY_LIMIT,
            "peak plugin memory was {} bytes ({:.2} MiB), limit under {} bytes ({:.2} MiB)",
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            metrics::MEMORY_LIMIT,
            metrics::mib(metrics::MEMORY_LIMIT)
        );
        Ok(())
    }
}

fn max(runs: &[GateRun], field: impl Fn(&GateRun) -> Duration) -> Duration {
    runs.iter().map(field).max().unwrap_or_default()
}

pub fn run_gate() -> Result<()> {
    let mut runs = Vec::with_capacity(RUNS);
    for index in 0..RUNS {
        let baseline = gate::measure_baseline(Workload::InFlight, index)
            .with_context(|| format!("baseline run {}", index + 1))?;
        let plugin = gate::measure_plugin(Workload::InFlight, index)
            .with_context(|| format!("plugin run {}", index + 1))?;
        let cancel =
            cancel::measure_all().with_context(|| format!("cancellation run {}", index + 1))?;
        let run = GateRun::new(plugin.p99, baseline, cancel, plugin.memory);
        run.print(&format!("formatter run {}", index + 1));
        runs.push(run);
    }
    let worst = GateRun::worst(&runs);
    worst.print(&format!("formatter worst of {RUNS}"));
    worst.assert_limits()?;
    let _ = fs::remove_dir_all(fixture::gate_workspace());
    Ok(())
}

pub fn run_validation() -> Result<()> {
    validation::run()
}
