use super::fuzzy::PendingCall;
use super::host::ConformanceHost;

impl ConformanceHost {
    pub(crate) fn set_stale_revision(&self, stale: bool) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .stale_revision = stale;
    }

    pub(crate) fn set_stale_once(&self) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .stale_once = true;
    }

    pub(crate) fn set_state_buffer_after_stale(&self, buffer: u64) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .state_buffer_after_stale = Some(buffer);
    }

    pub(crate) fn set_oversize_response(&self, oversize: bool) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .oversize_response = oversize;
    }

    pub(crate) fn set_invalid_position(&self, invalid: bool) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .invalid_position = invalid;
    }

    pub(crate) fn withhold_host_responses(&self) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .withhold = true;
    }

    pub(crate) fn withhold_apply_edit(&self) {
        self.policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .withhold_method = Some("editor.apply_edit".to_string());
    }

    pub(crate) fn release_host_responses(&self) {
        let deferred = {
            let mut policy = self
                .policy
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            policy.withhold = false;
            policy.withhold_method = None;
            std::mem::take(&mut policy.deferred)
        };
        for response in deferred {
            let _ = self
                .host
                .respond(&response.plugin, response.id, response.result);
            self.mark_responded(response.index);
        }
    }

    pub(crate) fn respond_pending(
        &self,
        pending: PendingCall,
        result: Result<serde_json::Value, kawi_plugin::RpcError>,
    ) {
        let _ = self.host.respond(&pending.plugin, pending.id, result);
        self.mark_responded(pending.index);
    }

    fn mark_responded(&self, index: usize) {
        if let Some(request) = self
            .observation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .host_requests
            .get_mut(index)
        {
            request.responded = true;
        }
    }
}
