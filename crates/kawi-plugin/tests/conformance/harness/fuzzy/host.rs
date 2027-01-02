use serde_json::Value;

use kawi_plugin::RpcError;

use super::super::host::ConformanceHost;
use super::{FuzzyScript, JOB_ID};

impl ConformanceHost {
    pub(crate) fn fuzzy_with(&self, change: impl FnOnce(&mut FuzzyScript)) {
        let mut policy = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        change(policy.fuzzy.as_mut().expect("fuzzy script"));
    }

    pub(crate) fn fuzzy_push_batch(&self, batch: Vec<Value>) {
        self.fuzzy_push_batch_to(JOB_ID, batch);
    }

    pub(crate) fn fuzzy_push_batch_to(&self, job: u64, batch: Vec<Value>) {
        self.core
            .push_job_events(job, batch)
            .expect("scripted job exists");
    }

    pub(crate) fn fuzzy_push_poll_error(&self, error: RpcError) {
        self.core.queue_job_poll_error(JOB_ID, error);
    }

    pub(crate) fn fuzzy_push_event(&self, event: Value) {
        let delivery = {
            let mut policy = self
                .policy
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            policy
                .fuzzy
                .as_mut()
                .expect("fuzzy script")
                .push_event(event.clone())
        };
        if delivery {
            assert!(
                self.core.respond_pending("ui.overlay_wait", Ok(event)),
                "{}: no pending overlay wait",
                self.label()
            );
        }
    }
}
