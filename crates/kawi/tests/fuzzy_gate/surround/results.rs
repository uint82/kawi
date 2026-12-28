use std::time::Duration;

use crate::metrics::{self, MemoryStats};

#[derive(Clone, Copy, Debug)]
pub struct RunMetrics {
    plugin_p99: Duration,
    baseline_p99: Duration,
    added_p99: Duration,
    memory: MemoryStats,
}

impl RunMetrics {
    pub fn new(plugin_p99: Duration, baseline_p99: Duration, memory: MemoryStats) -> Self {
        Self {
            plugin_p99,
            baseline_p99,
            added_p99: plugin_p99.saturating_sub(baseline_p99),
            memory,
        }
    }

    // Takes each metric's maximum independently, so plugin and baseline
    // references can come from different runs.
    pub fn worst(runs: &[Self]) -> Self {
        let memory = runs
            .iter()
            .map(|run| run.memory)
            .max_by_key(|memory| memory.total_bytes())
            .expect("at least one gate run");
        Self {
            plugin_p99: max(runs, |run| run.plugin_p99),
            baseline_p99: max(runs, |run| run.baseline_p99),
            added_p99: max(runs, |run| run.added_p99),
            memory,
        }
    }

    pub fn print(&self, workload: &str, label: &str) {
        println!(
            "{workload} {label}: plugin_p99={:.3}ms baseline_p99={:.3}ms added_p99={:.3}ms memory={} bytes ({:.2} MiB; guest={} job={} event={} overlay={})",
            metrics::millis(self.plugin_p99),
            metrics::millis(self.baseline_p99),
            metrics::millis(self.added_p99),
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            self.memory.guest_bytes,
            self.memory.job_bytes,
            self.memory.event_bytes,
            self.memory.overlay_bytes,
        );
    }

    pub fn assert_limits(&self, workload: &str) {
        assert!(
            self.added_p99 < metrics::KEY_ADDED_LIMIT,
            "{workload} added p99 was {:.3}ms (plugin {:.3}ms, baseline {:.3}ms), limit < {:.3}ms",
            metrics::millis(self.added_p99),
            metrics::millis(self.plugin_p99),
            metrics::millis(self.baseline_p99),
            metrics::millis(metrics::KEY_ADDED_LIMIT)
        );
        assert!(
            self.memory.total_bytes() < metrics::MEMORY_LIMIT,
            "{workload} peak plugin memory was {} bytes ({:.2} MiB), limit < {} bytes ({:.2} MiB)",
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            metrics::MEMORY_LIMIT,
            metrics::mib(metrics::MEMORY_LIMIT)
        );
    }
}

fn max(runs: &[RunMetrics], field: impl Fn(&RunMetrics) -> Duration) -> Duration {
    runs.iter().map(field).max().unwrap_or_default()
}
