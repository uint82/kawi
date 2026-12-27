use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone)]
pub struct ProcessPool {
    inner: Arc<PoolState>,
}

struct PoolState {
    limit: usize,
    active: Mutex<HashMap<String, usize>>,
}

pub struct ProcessSlot {
    pool: ProcessPool,
    owner: String,
}

impl ProcessPool {
    pub fn new(limit: usize) -> Self {
        Self {
            inner: Arc::new(PoolState {
                limit,
                active: Mutex::new(HashMap::new()),
            }),
        }
    }

    pub fn limit(&self) -> usize {
        self.inner.limit
    }

    pub fn active(&self, owner: &str) -> usize {
        lock(&self.inner.active).get(owner).copied().unwrap_or(0)
    }

    pub fn acquire(&self, owner: &str) -> Option<ProcessSlot> {
        let mut active = lock(&self.inner.active);
        let count = active.get(owner).copied().unwrap_or(0);
        if count >= self.inner.limit {
            return None;
        }
        active.insert(owner.to_string(), count + 1);
        Some(ProcessSlot {
            pool: self.clone(),
            owner: owner.to_string(),
        })
    }

    fn release(&self, owner: &str) {
        let mut active = lock(&self.inner.active);
        let Some(count) = active.get(owner).copied() else {
            return;
        };
        if count <= 1 {
            active.remove(owner);
        } else {
            active.insert(owner.to_string(), count - 1);
        }
    }
}

impl Drop for ProcessSlot {
    fn drop(&mut self) {
        self.pool.release(&self.owner);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_each_owner_independently() {
        let pool = ProcessPool::new(2);
        let first = pool.acquire("one").expect("first slot");
        let _second = pool.acquire("one").expect("second slot");
        assert!(pool.acquire("one").is_none());
        assert!(pool.acquire("two").is_some());
        drop(first);
        assert!(pool.acquire("one").is_some());
    }

    #[test]
    fn clones_share_the_same_slots() {
        let pool = ProcessPool::new(1);
        let clone = pool.clone();
        let _slot = pool.acquire("plugin").expect("slot");
        assert!(clone.acquire("plugin").is_none());
    }

    #[test]
    fn dropping_a_slot_releases_it() {
        let pool = ProcessPool::new(1);
        drop(pool.acquire("plugin").expect("slot"));
        assert!(pool.acquire("plugin").is_some());
    }

    #[test]
    fn active_counts_slots_per_owner() {
        let pool = ProcessPool::new(2);
        let _first = pool.acquire("one").expect("first slot");
        let _second = pool.acquire("one").expect("second slot");
        assert_eq!(pool.active("one"), 2);
        assert_eq!(pool.active("two"), 0);
    }
}
