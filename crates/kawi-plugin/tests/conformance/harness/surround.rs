mod script;

use serde_json::Value;

pub(super) use script::SurroundScript;

use super::driver::Driver;

impl Driver {
    pub(crate) fn surround_reply(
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
            let Some(script) = policy.surround.as_mut() else {
                return false;
            };
            script.reply(method, params)
        };
        let Some(result) = reply else {
            return false;
        };
        if method == "editor.apply_edit" && result.is_ok() {
            self.observation
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .applied_edits += 1;
        }
        let _ = self.host.respond(plugin, id, result);
        self.mark_responded(index);
        true
    }
}
