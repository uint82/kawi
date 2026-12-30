use std::time::Duration;

use crate::metrics::{self, MemoryStats};

#[derive(Clone, Copy, Debug)]
pub struct WorkloadMetrics {
    plugin_p99: Duration,
    baseline_p99: Duration,
    added_p99: Duration,
}

impl WorkloadMetrics {
    pub fn new(plugin_p99: Duration, baseline_p99: Duration) -> Self {
        Self {
            plugin_p99,
            baseline_p99,
            added_p99: plugin_p99.saturating_sub(baseline_p99),
        }
    }

    pub fn worst<'a>(runs: impl IntoIterator<Item = &'a Self>) -> Self {
        let mut runs = runs.into_iter();
        let first = *runs.next().expect("at least one workload run");
        runs.fold(first, |worst, run| Self {
            plugin_p99: worst.plugin_p99.max(run.plugin_p99),
            baseline_p99: worst.baseline_p99.max(run.baseline_p99),
            added_p99: worst.added_p99.max(run.added_p99),
        })
    }

    fn within_latency_limit(&self) -> bool {
        self.added_p99 < metrics::KEY_ADDED_LIMIT
    }

    fn assert_latency(&self, workload: &str) {
        assert!(
            self.within_latency_limit(),
            "{workload} added p99 was {:.3}ms (plugin {:.3}ms, baseline {:.3}ms), limit < {:.3}ms",
            metrics::millis(self.added_p99),
            metrics::millis(self.plugin_p99),
            metrics::millis(self.baseline_p99),
            metrics::millis(metrics::KEY_ADDED_LIMIT)
        );
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WorkloadResult {
    metrics: WorkloadMetrics,
    memory: MemoryStats,
}

impl WorkloadResult {
    pub fn new(plugin_p99: Duration, baseline_p99: Duration, memory: MemoryStats) -> Self {
        Self {
            metrics: WorkloadMetrics::new(plugin_p99, baseline_p99),
            memory,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RunMetrics {
    editing: WorkloadMetrics,
    in_flight: WorkloadMetrics,
    memory: MemoryStats,
}

impl RunMetrics {
    pub fn new(editing: WorkloadResult, in_flight: WorkloadResult) -> Self {
        Self {
            editing: editing.metrics,
            in_flight: in_flight.metrics,
            memory: max_memory(editing.memory, in_flight.memory),
        }
    }

    pub fn worst(runs: &[Self]) -> Self {
        let memory = runs
            .iter()
            .map(|run| run.memory)
            .max_by_key(|memory| memory.total_bytes())
            .expect("at least one gate run");
        Self {
            editing: WorkloadMetrics::worst(runs.iter().map(|run| &run.editing)),
            in_flight: WorkloadMetrics::worst(runs.iter().map(|run| &run.in_flight)),
            memory,
        }
    }

    pub fn print(&self, first: &str, second: &str, label: &str) {
        println!(
            "{label}: {first}_plugin_p99={:.3}ms {first}_baseline_p99={:.3}ms {first}_added_p99={:.3}ms {second}_plugin_p99={:.3}ms {second}_baseline_p99={:.3}ms {second}_added_p99={:.3}ms memory={} bytes ({:.2} MiB; guest={} job={} event={} overlay={})",
            metrics::millis(self.editing.plugin_p99),
            metrics::millis(self.editing.baseline_p99),
            metrics::millis(self.editing.added_p99),
            metrics::millis(self.in_flight.plugin_p99),
            metrics::millis(self.in_flight.baseline_p99),
            metrics::millis(self.in_flight.added_p99),
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            self.memory.guest_bytes,
            self.memory.job_bytes,
            self.memory.event_bytes,
            self.memory.overlay_bytes,
        );
    }

    pub fn assert_limits(&self, first: &str, second: &str) {
        self.editing.assert_latency(first);
        self.in_flight.assert_latency(second);
        assert!(
            memory_within_limit(self.memory),
            "peak plugin memory was {} bytes ({:.2} MiB), limit under {} bytes ({:.2} MiB)",
            self.memory.total_bytes(),
            metrics::mib(self.memory.total_bytes()),
            metrics::MEMORY_LIMIT,
            metrics::mib(metrics::MEMORY_LIMIT)
        );
    }
}

fn max_memory(left: MemoryStats, right: MemoryStats) -> MemoryStats {
    if right.total_bytes() > left.total_bytes() {
        right
    } else {
        left
    }
}

fn memory_within_limit(memory: MemoryStats) -> bool {
    memory.total_bytes() < metrics::MEMORY_LIMIT
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn memory(guest_bytes: usize, job_bytes: usize) -> MemoryStats {
        MemoryStats {
            guest_bytes,
            job_bytes,
            ..MemoryStats::default()
        }
    }

    #[test]
    fn added_latency_does_not_go_negative() {
        let metrics = WorkloadMetrics::new(Duration::from_millis(2), Duration::from_millis(5));
        assert_eq!(metrics.added_p99, Duration::ZERO);
    }

    #[test]
    fn worst_takes_each_peak_independently_across_workloads_and_runs() {
        let first = RunMetrics::new(
            WorkloadResult::new(
                Duration::from_millis(10),
                Duration::from_millis(4),
                memory(30, 10),
            ),
            WorkloadResult::new(
                Duration::from_millis(12),
                Duration::from_millis(7),
                memory(20, 20),
            ),
        );
        let second = RunMetrics::new(
            WorkloadResult::new(
                Duration::from_millis(8),
                Duration::from_millis(6),
                memory(50, 5),
            ),
            WorkloadResult::new(
                Duration::from_millis(20),
                Duration::from_millis(7),
                memory(40, 30),
            ),
        );
        let worst = RunMetrics::worst(&[first, second]);
        assert_eq!(worst.editing.plugin_p99, Duration::from_millis(10));
        assert_eq!(worst.editing.baseline_p99, Duration::from_millis(6));
        assert_eq!(worst.editing.added_p99, Duration::from_millis(6));
        assert_eq!(worst.in_flight.plugin_p99, Duration::from_millis(20));
        assert_eq!(worst.in_flight.baseline_p99, Duration::from_millis(7));
        assert_eq!(worst.in_flight.added_p99, Duration::from_millis(13));
        assert_eq!(worst.memory.total_bytes(), 70);
    }

    #[test]
    fn run_memory_takes_the_larger_workload_peak() {
        let run = RunMetrics::new(
            WorkloadResult::new(Duration::ZERO, Duration::ZERO, memory(40, 10)),
            WorkloadResult::new(Duration::ZERO, Duration::ZERO, memory(20, 40)),
        );
        assert_eq!(run.memory.total_bytes(), 60);
        assert_eq!(run.memory.guest_bytes, 20);
    }

    #[test]
    fn latency_and_memory_limits_are_strict() {
        let at_latency_limit = WorkloadMetrics::new(metrics::KEY_ADDED_LIMIT, Duration::ZERO);
        assert!(!at_latency_limit.within_latency_limit());
        let below_latency_limit = WorkloadMetrics::new(
            metrics::KEY_ADDED_LIMIT - Duration::from_nanos(1),
            Duration::ZERO,
        );
        assert!(below_latency_limit.within_latency_limit());

        let at_memory_limit = MemoryStats {
            guest_bytes: metrics::MEMORY_LIMIT,
            ..MemoryStats::default()
        };
        assert!(!memory_within_limit(at_memory_limit));
        let below_memory_limit = MemoryStats {
            guest_bytes: metrics::MEMORY_LIMIT - 1,
            ..MemoryStats::default()
        };
        assert!(memory_within_limit(below_memory_limit));
    }
}
