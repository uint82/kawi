use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMemoryStats {
    pub guest_bytes: usize,
    pub job_bytes: usize,
    pub event_bytes: usize,
    pub overlay_bytes: usize,
}

impl PluginMemoryStats {
    pub fn total_bytes(self) -> usize {
        self.guest_bytes + self.job_bytes + self.event_bytes + self.overlay_bytes
    }
}

#[derive(Clone, Default)]
pub(crate) struct PluginMemory {
    counters: Arc<Counters>,
}

#[derive(Default)]
struct Counters {
    guest_peak: AtomicUsize,
    job: Gauge,
    event: Gauge,
    overlay: Gauge,
}

#[derive(Default)]
struct Gauge {
    current: AtomicUsize,
    peak: AtomicUsize,
}

impl Gauge {
    fn add(&self, bytes: usize) {
        let current = self.current.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.peak.fetch_max(current, Ordering::Relaxed);
    }

    fn remove(&self, bytes: usize) {
        let previous = self.current.fetch_sub(bytes, Ordering::Relaxed);
        debug_assert!(previous >= bytes);
    }

    fn set(&self, bytes: usize) {
        self.current.store(bytes, Ordering::Relaxed);
        self.peak.fetch_max(bytes, Ordering::Relaxed);
    }

    fn peak(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }
}

impl PluginMemory {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(any(feature = "wasm", test))]
    pub(crate) fn record_guest(&self, bytes: usize) {
        self.counters.guest_peak.fetch_max(bytes, Ordering::Relaxed);
    }

    pub(crate) fn add_job(&self, bytes: usize) {
        self.counters.job.add(bytes);
    }

    pub(crate) fn remove_job(&self, bytes: usize) {
        self.counters.job.remove(bytes);
    }

    pub(crate) fn set_events(&self, bytes: usize) {
        self.counters.event.set(bytes);
    }

    pub(crate) fn set_overlay_bytes(&self, bytes: usize) {
        self.counters.overlay.set(bytes);
    }

    pub fn stats(&self) -> PluginMemoryStats {
        PluginMemoryStats {
            guest_bytes: self.counters.guest_peak.load(Ordering::Relaxed),
            job_bytes: self.counters.job.peak(),
            event_bytes: self.counters.event.peak(),
            overlay_bytes: self.counters.overlay.peak(),
        }
    }

    #[cfg(test)]
    pub(crate) fn current_job_bytes(&self) -> usize {
        self.counters.job.current.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn current_event_bytes(&self) -> usize {
        self.counters.event.current.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_peak_job_bytes_after_release() {
        let memory = PluginMemory::new();
        memory.add_job(40);
        memory.add_job(60);
        memory.remove_job(100);
        assert_eq!(memory.stats().job_bytes, 100);
        assert_eq!(memory.current_job_bytes(), 0);
    }

    #[test]
    fn reports_peak_event_bytes_after_clear() {
        let memory = PluginMemory::new();
        memory.set_events(50);
        memory.set_events(0);
        assert_eq!(memory.stats().event_bytes, 50);
        assert_eq!(memory.current_event_bytes(), 0);
    }

    #[test]
    fn sums_all_storage_categories() {
        let memory = PluginMemory::new();
        memory.record_guest(100);
        memory.add_job(20);
        memory.set_events(30);
        memory.set_overlay_bytes(40);
        assert_eq!(
            memory.stats(),
            PluginMemoryStats {
                guest_bytes: 100,
                job_bytes: 20,
                event_bytes: 30,
                overlay_bytes: 40,
            }
        );
        assert_eq!(memory.stats().total_bytes(), 190);
    }
}
