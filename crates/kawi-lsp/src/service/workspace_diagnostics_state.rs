use super::*;
use std::collections::HashMap;

pub(super) type WorkspaceProvider = (ClientKey, Option<String>);

#[derive(Default)]
pub(super) struct WorkspaceDiagnostics {
    pub pending: HashMap<RequestId, PendingWorkspace>,
    pub latest: HashMap<WorkspaceProvider, RequestId>,
    pub result_ids: HashMap<(ClientKey, Option<String>, PathBuf), String>,
}

pub(super) struct PendingWorkspace {
    pub key: ClientKey,
    pub identifier: Option<String>,
}

impl WorkspaceDiagnostics {
    pub(super) fn is_pending(&self, id: &RequestId) -> bool {
        self.pending.contains_key(id)
    }

    pub(super) fn fail_client(&mut self, key: &ClientKey) {
        self.pending.retain(|_, pending| &pending.key != key);
        self.latest.retain(|provider, _| &provider.0 != key);
        self.result_ids.retain(|provider, _| &provider.0 != key);
    }

    pub(super) fn forget_client(&mut self, key: &ClientKey) -> (Vec<RequestId>, usize) {
        let ids: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, pending)| &pending.key == key)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            self.pending.remove(id);
        }
        let active = self
            .latest
            .keys()
            .filter(|provider| &provider.0 == key)
            .count();
        self.latest.retain(|provider, _| &provider.0 != key);
        self.result_ids.retain(|provider, _| &provider.0 != key);
        (ids, active)
    }
}
