use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

pub const KEY_SAMPLES: usize = 1_000;
pub const FIRST_RESULT_LIMIT: Duration = Duration::from_millis(100);
pub const KEY_ADDED_LIMIT: Duration = Duration::from_millis(5);
pub const STALE_CANCEL_LIMIT: Duration = Duration::from_millis(50);
pub const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct MemoryStats {
    pub guest_bytes: usize,
    pub job_bytes: usize,
    pub event_bytes: usize,
    pub overlay_bytes: usize,
}

impl MemoryStats {
    pub fn total_bytes(self) -> usize {
        self.guest_bytes + self.job_bytes + self.event_bytes + self.overlay_bytes
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RunMetrics {
    pub command_first: Duration,
    pub keypress_first: Duration,
    pub plugin_nav_p99: Duration,
    pub baseline_nav_p99: Duration,
    pub added_nav_p99: Duration,
    pub plugin_query_p99: Duration,
    pub baseline_edit_p99: Duration,
    pub added_query_p99: Duration,
    pub stale_cancel: Duration,
    pub memory: MemoryStats,
}

impl RunMetrics {
    /// Takes each metric's maximum independently, so plugin and baseline
    /// reference values can come from different runs.
    pub fn worst(runs: &[Self]) -> Self {
        let memory = runs
            .iter()
            .map(|run| run.memory)
            .max_by_key(|memory| memory.total_bytes())
            .expect("at least one gate run");
        Self {
            command_first: max_duration(runs, |run| run.command_first),
            keypress_first: max_duration(runs, |run| run.keypress_first),
            plugin_nav_p99: max_duration(runs, |run| run.plugin_nav_p99),
            baseline_nav_p99: max_duration(runs, |run| run.baseline_nav_p99),
            added_nav_p99: max_duration(runs, |run| run.added_nav_p99),
            plugin_query_p99: max_duration(runs, |run| run.plugin_query_p99),
            baseline_edit_p99: max_duration(runs, |run| run.baseline_edit_p99),
            added_query_p99: max_duration(runs, |run| run.added_query_p99),
            stale_cancel: max_duration(runs, |run| run.stale_cancel),
            memory,
        }
    }

    pub fn print(&self, label: &str) {
        println!(
            "{label}: command_first={:.3}ms keypress_first={:.3}ms plugin_nav_p99={:.3}ms baseline_nav_p99={:.3}ms added_nav_p99={:.3}ms plugin_query_p99={:.3}ms baseline_edit_p99={:.3}ms added_query_p99={:.3}ms stale_cancel={:.3}ms memory={} bytes ({:.2} MiB; guest={} job={} event={} overlay={})",
            millis(self.command_first),
            millis(self.keypress_first),
            millis(self.plugin_nav_p99),
            millis(self.baseline_nav_p99),
            millis(self.added_nav_p99),
            millis(self.plugin_query_p99),
            millis(self.baseline_edit_p99),
            millis(self.added_query_p99),
            millis(self.stale_cancel),
            self.memory.total_bytes(),
            mib(self.memory.total_bytes()),
            self.memory.guest_bytes,
            self.memory.job_bytes,
            self.memory.event_bytes,
            self.memory.overlay_bytes,
        );
    }

    pub fn assert_limits(&self) {
        assert!(
            self.command_first <= FIRST_RESULT_LIMIT,
            "command first result took {:.3}ms, limit {:.3}ms",
            millis(self.command_first),
            millis(FIRST_RESULT_LIMIT)
        );
        assert!(
            self.keypress_first <= FIRST_RESULT_LIMIT,
            "keypress first result took {:.3}ms, limit {:.3}ms",
            millis(self.keypress_first),
            millis(FIRST_RESULT_LIMIT)
        );
        assert!(
            self.added_nav_p99 <= KEY_ADDED_LIMIT,
            "navigation p99 added {:.3}ms (plugin {:.3}ms, baseline {:.3}ms), limit {:.3}ms",
            millis(self.added_nav_p99),
            millis(self.plugin_nav_p99),
            millis(self.baseline_nav_p99),
            millis(KEY_ADDED_LIMIT)
        );
        assert!(
            self.added_query_p99 <= KEY_ADDED_LIMIT,
            "query p99 added {:.3}ms (plugin {:.3}ms, baseline edit {:.3}ms), limit {:.3}ms",
            millis(self.added_query_p99),
            millis(self.plugin_query_p99),
            millis(self.baseline_edit_p99),
            millis(KEY_ADDED_LIMIT)
        );
        assert!(
            self.stale_cancel <= STALE_CANCEL_LIMIT,
            "stale cancellation took {:.3}ms, limit {:.3}ms",
            millis(self.stale_cancel),
            millis(STALE_CANCEL_LIMIT)
        );
        assert!(
            self.memory.total_bytes() < MEMORY_LIMIT,
            "peak plugin memory was {} bytes ({:.2} MiB), limit under {} bytes ({:.2} MiB)",
            self.memory.total_bytes(),
            mib(self.memory.total_bytes()),
            MEMORY_LIMIT,
            mib(MEMORY_LIMIT)
        );
    }
}

pub fn p99(samples: &mut [Duration]) -> Duration {
    assert!(
        samples.len() >= KEY_SAMPLES,
        "p99 needs at least {KEY_SAMPLES} samples, got {}",
        samples.len()
    );
    samples.sort_unstable();
    let rank = (samples.len() * 99).div_ceil(100);
    samples[rank - 1]
}

pub fn read_memory_report(path: &Path, plugin: &str) -> Result<MemoryStats> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read memory report {}", path.display()))?;
    let report: serde_json::Value =
        serde_json::from_str(&text).context("failed to parse memory report JSON")?;
    let plugins = report
        .get("plugins")
        .and_then(serde_json::Value::as_object)
        .context("memory report has no plugins object")?;
    let stats = plugins
        .get(plugin)
        .with_context(|| format!("memory report has no {plugin} entry"))?;
    serde_json::from_value(stats.clone())
        .with_context(|| format!("failed to decode {plugin} memory stats"))
}

fn max_duration(runs: &[RunMetrics], field: impl Fn(&RunMetrics) -> Duration) -> Duration {
    runs.iter().map(field).max().unwrap_or_default()
}

pub(crate) fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

pub(crate) fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}
