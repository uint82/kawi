use std::collections::VecDeque;

use serde_json::{json, Value};

use kawi_plugin::{JobState, RpcError, OVERLAY_NOT_FOUND, UI_BUSY, WINDOW_NOT_FOUND};

const JOB_ID: u64 = 1;
#[cfg(feature = "wasm")]
const INITIAL_BUFFER_ID: u64 = 1;
const OPENED_BUFFER_ID: u64 = 2;
const OVERLAY_ID: u64 = 7;
const INACTIVE_WINDOW_ID: u64 = 9;
const OVERLAY_WIDTH: u32 = 60;
const OVERLAY_HEIGHT: u32 = 12;
const WINDOW_WIDTH: u32 = 80;
const WINDOW_HEIGHT: u32 = 24;

#[derive(Clone)]
pub(crate) struct PendingCall {
    pub(crate) plugin: String,
    pub(crate) id: Value,
    pub(crate) index: usize,
}

pub(crate) enum ScriptReply {
    Respond(Result<Value, RpcError>),
    Hold,
}

enum PollReply {
    Batch(Vec<Value>),
    Error(RpcError),
}

impl PollReply {
    fn into_result(self) -> Result<Value, RpcError> {
        match self {
            Self::Batch(batch) => Ok(Value::Array(batch)),
            Self::Error(error) => Err(error),
        }
    }
}

pub(crate) struct FuzzyScript {
    overlay_open: bool,
    pending_polls: Vec<PendingCall>,
    pending_waits: Vec<PendingCall>,
    poll_replies: VecDeque<PollReply>,
    overlay_events: VecDeque<Value>,
    job_state: JobState,
    exit_code: Option<i32>,
    fail_focus: bool,
    last_buffer: u64,
}

impl FuzzyScript {
    #[cfg(feature = "wasm")]
    pub(crate) fn new() -> Self {
        Self {
            overlay_open: false,
            pending_polls: Vec::new(),
            pending_waits: Vec::new(),
            poll_replies: VecDeque::new(),
            overlay_events: VecDeque::new(),
            job_state: JobState::Running,
            exit_code: None,
            fail_focus: false,
            last_buffer: INITIAL_BUFFER_ID,
        }
    }

    pub(crate) fn set_fail_focus(&mut self, fail: bool) {
        self.fail_focus = fail;
    }

    pub(crate) fn reply(
        &mut self,
        method: &str,
        params: &Value,
        call: PendingCall,
    ) -> Option<ScriptReply> {
        Some(match method {
            "command.register" => ScriptReply::Respond(self.register_command(params)),
            "keymap.set" => ScriptReply::Respond(self.set_keymap(params)),
            "ui.message" => ScriptReply::Respond(Ok(Value::Null)),
            "process.open" => ScriptReply::Respond(Ok(json!({ "job": JOB_ID }))),
            "process.poll" => return Some(self.poll(call)),
            "process.status" => ScriptReply::Respond(Ok(json!({
                "state": self.job_state,
                "exit_code": self.exit_code,
                "signal": null,
            }))),
            "process.kill" => {
                self.job_state = JobState::Killed;
                self.pending_polls.clear();
                self.poll_replies.clear();
                ScriptReply::Respond(Ok(Value::Null))
            }
            "ui.overlay_open" => {
                self.overlay_open = true;
                ScriptReply::Respond(Ok(json!({
                    "overlay": OVERLAY_ID,
                    "width": OVERLAY_WIDTH,
                    "height": OVERLAY_HEIGHT,
                })))
            }
            "ui.overlay_update" => ScriptReply::Respond(self.update(params)),
            "ui.overlay_close" => ScriptReply::Respond(self.close()),
            "ui.overlay_wait" => return Some(self.wait(call)),
            "buffer.open" => ScriptReply::Respond(self.open_buffer(params)),
            "window.list" => ScriptReply::Respond(self.list_windows()),
            "window.focus" => ScriptReply::Respond(self.focus(params)),
            _ => return None,
        })
    }

    fn register_command(&self, params: &Value) -> Result<Value, RpcError> {
        let id = params["id"].as_str().unwrap_or_default();
        Ok(json!({
            "id": id,
            "name": format!("fuzzy-finder.{id}"),
            "title": params["title"],
            "description": params["description"].as_str().unwrap_or_default(),
            "aliases": params["aliases"],
        }))
    }

    fn set_keymap(&self, params: &Value) -> Result<Value, RpcError> {
        Ok(json!({
            "mode": params["mode"],
            "keys": params["keys"],
            "command": params["command"],
            "description": params["description"],
        }))
    }

    fn poll(&mut self, call: PendingCall) -> ScriptReply {
        if let Some(reply) = self.poll_replies.pop_front() {
            return ScriptReply::Respond(reply.into_result());
        }
        self.pending_polls.push(call);
        ScriptReply::Hold
    }

    fn update(&self, params: &Value) -> Result<Value, RpcError> {
        if !self.overlay_open || params["overlay"].as_u64() != Some(OVERLAY_ID) {
            return Err(RpcError::new(OVERLAY_NOT_FOUND, "overlay is closed"));
        }
        Ok(Value::Null)
    }

    fn close(&mut self) -> Result<Value, RpcError> {
        if !self.overlay_open {
            return Err(RpcError::new(OVERLAY_NOT_FOUND, "overlay is closed"));
        }
        self.overlay_open = false;
        self.pending_waits.clear();
        Ok(Value::Null)
    }

    fn wait(&mut self, call: PendingCall) -> ScriptReply {
        if !self.overlay_open {
            return ScriptReply::Respond(Err(RpcError::new(
                OVERLAY_NOT_FOUND,
                "overlay is closed",
            )));
        }
        if !self.pending_waits.is_empty() {
            return ScriptReply::Respond(Err(RpcError::new(
                UI_BUSY,
                "overlay already has a waiting request",
            )));
        }
        if let Some(event) = self.overlay_events.pop_front() {
            return ScriptReply::Respond(Ok(event));
        }
        self.pending_waits.push(call);
        ScriptReply::Hold
    }

    fn open_buffer(&mut self, params: &Value) -> Result<Value, RpcError> {
        self.last_buffer = OPENED_BUFFER_ID;
        Ok(json!({
            "buffer": OPENED_BUFFER_ID,
            "revision": 1,
            "path": params["path"],
            "language": null,
            "modified": false,
            "text": null,
        }))
    }

    fn list_windows(&self) -> Result<Value, RpcError> {
        Ok(json!([{
            "window": INACTIVE_WINDOW_ID,
            "buffer": self.last_buffer,
            "active": false,
            "width": WINDOW_WIDTH,
            "height": WINDOW_HEIGHT,
        }]))
    }

    fn focus(&self, params: &Value) -> Result<Value, RpcError> {
        if self.fail_focus {
            return Err(RpcError::new(WINDOW_NOT_FOUND, "window not found"));
        }
        let window = params["window"].as_u64().unwrap_or(INACTIVE_WINDOW_ID);
        Ok(json!({
            "window": window,
            "buffer": self.last_buffer,
            "active": true,
            "width": WINDOW_WIDTH,
            "height": WINDOW_HEIGHT,
        }))
    }

    pub(crate) fn push_batch(
        &mut self,
        batch: Vec<Value>,
    ) -> Option<(PendingCall, Result<Value, RpcError>)> {
        self.note_exit(&batch);
        self.deliver_poll(PollReply::Batch(batch))
    }

    pub(crate) fn push_poll_error(
        &mut self,
        error: RpcError,
    ) -> Option<(PendingCall, Result<Value, RpcError>)> {
        self.deliver_poll(PollReply::Error(error))
    }

    fn deliver_poll(&mut self, reply: PollReply) -> Option<(PendingCall, Result<Value, RpcError>)> {
        match self.pending_polls.first().cloned() {
            Some(call) => {
                self.pending_polls.remove(0);
                Some((call, reply.into_result()))
            }
            None => {
                self.poll_replies.push_back(reply);
                None
            }
        }
    }

    pub(crate) fn push_event(
        &mut self,
        event: Value,
    ) -> Option<(PendingCall, Result<Value, RpcError>)> {
        if event["kind"].as_str() == Some("closed") {
            self.overlay_open = false;
        }
        match self.pending_waits.first().cloned() {
            Some(call) => {
                self.pending_waits.remove(0);
                Some((call, Ok(event)))
            }
            None => {
                self.overlay_events.push_back(event);
                None
            }
        }
    }

    fn note_exit(&mut self, batch: &[Value]) {
        for event in batch {
            if event["event"].as_str() != Some("job_exited") {
                continue;
            }
            let payload = &event["payload"];
            if let Ok(state) = serde_json::from_value::<JobState>(payload["state"].clone()) {
                self.job_state = state;
            }
            self.exit_code = payload["exit_code"].as_i64().map(|code| code as i32);
        }
    }
}
