use serde_json::Value;

use kawi_plugin::RpcError;

use super::super::driver::Driver;
use super::super::host::ConformanceHost;
use super::{FuzzyScript, PendingCall, ScriptReply};

impl Driver {
    pub(crate) fn fuzzy_reply(
        &self,
        plugin: &str,
        id: Value,
        method: &str,
        params: &Value,
        index: usize,
    ) -> bool {
        let reply = {
            let mut policy = self
                .policy
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(script) = policy.fuzzy.as_mut() else {
                return false;
            };
            script.reply(
                method,
                params,
                PendingCall {
                    plugin: plugin.to_string(),
                    id: id.clone(),
                    index,
                },
            )
        };
        match reply {
            Some(ScriptReply::Respond(result)) => {
                let _ = self.host.respond(plugin, id, result);
                self.mark_responded(index);
                true
            }
            Some(ScriptReply::Hold) => {
                self.mark_deferred(index);
                true
            }
            None => false,
        }
    }
}

impl ConformanceHost {
    pub(crate) fn fuzzy_with(&self, change: impl FnOnce(&mut FuzzyScript)) {
        let mut policy = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        change(policy.fuzzy.as_mut().expect("fuzzy script"));
    }

    pub(crate) fn fuzzy_push_batch(&self, batch: Vec<Value>) {
        let delivery = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .fuzzy
            .as_mut()
            .expect("fuzzy script")
            .push_batch(batch);
        if let Some((call, result)) = delivery {
            self.respond_pending(call, result);
        }
    }

    pub(crate) fn fuzzy_push_poll_error(&self, error: RpcError) {
        let delivery = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .fuzzy
            .as_mut()
            .expect("fuzzy script")
            .push_poll_error(error);
        if let Some((call, result)) = delivery {
            self.respond_pending(call, result);
        }
    }

    pub(crate) fn fuzzy_push_event(&self, event: Value) {
        let delivery = self
            .policy
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .fuzzy
            .as_mut()
            .expect("fuzzy script")
            .push_event(event);
        if let Some((call, result)) = delivery {
            self.respond_pending(call, result);
        }
    }
}
