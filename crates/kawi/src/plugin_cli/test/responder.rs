use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use kawi_plugin::INTERNAL_ERROR;
use kawi_plugin::{HostPaths, HostResponder, RpcError, ScriptReply};
use serde_json::Value;

use super::model::{ErrorSpec, ReplyOutcome, ScriptedReply};
use super::paths;

#[derive(Clone, Copy)]
enum HoldStatus {
    Requested,
    Released,
}

#[derive(Default)]
struct State {
    replies: BTreeMap<String, VecDeque<ScriptedReply>>,
    holds: BTreeMap<String, HoldStatus>,
}

struct Shared {
    paths: OnceLock<HostPaths>,
    state: Mutex<State>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

pub struct TestResponder {
    shared: Arc<Shared>,
}

#[derive(Clone)]
pub struct ResponderControl {
    shared: Arc<Shared>,
}

pub fn responder(
    replies: BTreeMap<String, VecDeque<ScriptedReply>>,
) -> (TestResponder, ResponderControl) {
    let shared = Arc::new(Shared {
        paths: OnceLock::new(),
        state: Mutex::new(State {
            replies,
            holds: BTreeMap::new(),
        }),
    });
    (
        TestResponder {
            shared: Arc::clone(&shared),
        },
        ResponderControl { shared },
    )
}

impl HostResponder for TestResponder {
    fn configure(&mut self, paths: &HostPaths) {
        let _ = self.shared.paths.set(paths.clone());
    }

    fn reply(&mut self, method: &str, _params: &Value) -> Option<ScriptReply> {
        let Some(paths) = self.shared.paths.get().cloned() else {
            return Some(ScriptReply::Respond(Err(RpcError::new(
                INTERNAL_ERROR,
                "responder paths were not configured",
            ))));
        };
        let mut state = self.shared.lock();
        let reply = state.replies.get_mut(method)?.pop_front()?;
        match reply.hold {
            Some(name) => {
                state.holds.insert(name.clone(), HoldStatus::Requested);
                let result = resolve_outcome(reply.outcome, &paths);
                Some(ScriptReply::HoldNamed { name, result })
            }
            None => Some(ScriptReply::Respond(resolve_outcome(reply.outcome, &paths))),
        }
    }
}

impl ResponderControl {
    pub fn check_release(&self, name: &str) -> Result<(), String> {
        let state = self.shared.lock();
        match state.holds.get(name) {
            None => Err(format!("unknown hold: {name}")),
            Some(HoldStatus::Released) => Err(format!("hold was already released: {name}")),
            Some(HoldStatus::Requested) => Ok(()),
        }
    }

    pub fn mark_released(&self, name: &str) -> Result<(), String> {
        let mut state = self.shared.lock();
        let Some(status) = state.holds.get_mut(name) else {
            return Err(format!("unknown hold: {name}"));
        };
        *status = HoldStatus::Released;
        Ok(())
    }

    pub fn leftover_holds(&self) -> Vec<String> {
        let state = self.shared.lock();
        state
            .holds
            .iter()
            .filter(|(_, status)| matches!(status, HoldStatus::Requested))
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub fn leftover_replies(&self) -> Vec<(String, usize)> {
        let state = self.shared.lock();
        state
            .replies
            .iter()
            .filter(|(_, queue)| !queue.is_empty())
            .map(|(method, queue)| (method.clone(), queue.len()))
            .collect()
    }
}

fn resolve_outcome(outcome: ReplyOutcome, paths: &HostPaths) -> Result<Value, RpcError> {
    match outcome {
        ReplyOutcome::Ok(value) => Ok(paths::resolve_value(&value, paths)),
        ReplyOutcome::Error(spec) => Err(resolve_error(spec, paths)),
    }
}

fn resolve_error(spec: ErrorSpec, paths: &HostPaths) -> RpcError {
    let message = spec.message.unwrap_or(spec.default_message);
    let data = spec.data.map(|data| paths::resolve_value(&data, paths));
    RpcError {
        code: spec.code,
        message,
        data,
    }
}
