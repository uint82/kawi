use super::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) type ProviderKey = (ClientKey, PathBuf, Option<String>);

#[derive(Default)]
pub(super) struct PullDiagnostics {
    pub deadlines: HashMap<PathBuf, Instant>,
    pub paused: bool,
    // Paths waiting while the editor hides diagnostics. Leaving that mode
    // pulls them at once rather than showing stale squiggles.
    pub deferred: HashSet<PathBuf>,
    pub pending: HashMap<RequestId, PendingDiagnostic>,
    pub latest: HashMap<ProviderKey, RequestId>,
    pub result_ids: HashMap<ProviderKey, String>,
}

pub(super) struct PendingDiagnostic {
    pub key: ClientKey,
    pub path: PathBuf,
    pub version: i32,
    pub encoding: PositionEncodingKind,
    pub identifier: Option<String>,
}

impl PullDiagnostics {
    pub(super) fn is_pending(&self, id: &RequestId) -> bool {
        self.pending.contains_key(id)
    }

    pub(super) fn next_deadline(&self) -> Option<Duration> {
        self.deadlines
            .values()
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
            .min()
    }

    pub(super) fn forget_path(&mut self, path: &Path) -> Vec<(ClientKey, RequestId)> {
        self.deadlines.remove(path);
        self.deferred.remove(path);
        self.result_ids.retain(|key, _| key.1 != path);
        self.latest.retain(|key, _| key.1 != path);
        self.take_pending(path)
    }

    pub(super) fn forget_client(&mut self, key: &ClientKey) -> Vec<(ClientKey, RequestId)> {
        self.latest.retain(|provider, _| &provider.0 != key);
        self.result_ids.retain(|provider, _| &provider.0 != key);
        let ids: Vec<(ClientKey, RequestId)> = self
            .pending
            .iter()
            .filter(|(_, pending)| &pending.key == key)
            .map(|(id, pending)| (pending.key.clone(), id.clone()))
            .collect();
        for (_, id) in &ids {
            self.pending.remove(id);
        }
        ids
    }

    pub(super) fn take_pending(&mut self, path: &Path) -> Vec<(ClientKey, RequestId)> {
        let ids: Vec<(ClientKey, RequestId)> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.path == path)
            .map(|(id, pending)| (pending.key.clone(), id.clone()))
            .collect();
        for (_, id) in &ids {
            self.pending.remove(id);
        }
        ids
    }

    pub(super) fn fail_client(&mut self, key: &ClientKey) {
        self.pending.retain(|_, pending| &pending.key != key);
        self.latest.retain(|provider, _| &provider.0 != key);
        self.result_ids.retain(|provider, _| &provider.0 != key);
    }
}
