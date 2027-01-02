use std::collections::VecDeque;

use serde_json::{json, Value};

use kawi_plugin::{RpcError, ScriptReply, OVERLAY_NOT_FOUND, UI_BUSY, WINDOW_NOT_FOUND};

use super::buffers::Buffers;

#[cfg(feature = "wasm")]
const JOB_ID: u64 = 1;
#[cfg(feature = "wasm")]
const INITIAL_BUFFER_ID: u64 = 1;
const PROGRESS_ID: u64 = 1;
const OVERLAY_ID: u64 = 7;
const INACTIVE_WINDOW_ID: u64 = 9;
const OVERLAY_WIDTH: u32 = 60;
const OVERLAY_HEIGHT: u32 = 12;
const WINDOW_WIDTH: u32 = 80;
const WINDOW_HEIGHT: u32 = 24;

pub(crate) struct FuzzyScript {
    overlay_open: bool,
    waiting: bool,
    overlay_events: VecDeque<Value>,
    fail_focus: bool,
    buffers: Buffers,
    input_reply: Value,
    confirm_reply: Value,
    progress_updates: usize,
    progress_cancel_at: Option<usize>,
    next_job: u64,
}

impl FuzzyScript {
    #[cfg(feature = "wasm")]
    pub(crate) fn new() -> Self {
        Self {
            overlay_open: false,
            waiting: false,
            overlay_events: VecDeque::new(),
            fail_focus: false,
            buffers: Buffers::new(INITIAL_BUFFER_ID),
            input_reply: json!({ "kind": "canceled" }),
            confirm_reply: json!({ "kind": "canceled" }),
            progress_updates: 0,
            progress_cancel_at: None,
            next_job: JOB_ID,
        }
    }

    pub(crate) fn set_fail_focus(&mut self, fail: bool) {
        self.fail_focus = fail;
    }

    pub(crate) fn set_lines(&mut self, lines: Vec<String>) {
        self.buffers.set_lines(lines);
    }

    pub(crate) fn set_replacement(&mut self, text: &str) {
        self.input_reply = json!({ "kind": "text", "value": text });
    }

    pub(crate) fn set_confirm(&mut self, confirmed: bool) {
        self.confirm_reply = json!({ "kind": "confirmed", "value": confirmed });
    }

    pub(crate) fn set_progress_cancel_at(&mut self, update: usize) {
        self.progress_cancel_at = Some(update);
    }

    pub(crate) fn set_fail_apply_path(&mut self, path: &str) {
        self.buffers.set_fail_apply_path(path);
    }

    pub(crate) fn reply(&mut self, method: &str, params: &Value) -> Option<ScriptReply> {
        Some(match method {
            "command.register" => ScriptReply::Respond(self.register_command(params)),
            "keymap.set" => ScriptReply::Respond(self.set_keymap(params)),
            "ui.message" => ScriptReply::Respond(Ok(Value::Null)),
            "ui.input" => ScriptReply::Respond(Ok(self.input_reply.clone())),
            "ui.confirm" => ScriptReply::Respond(Ok(self.confirm_reply.clone())),
            "ui.progress_start" => ScriptReply::Respond(Ok(json!({ "id": PROGRESS_ID }))),
            "ui.progress_update" => ScriptReply::Respond(Ok(self.update_progress())),
            "ui.progress_finish" => ScriptReply::Respond(Ok(Value::Null)),
            "process.open" => ScriptReply::Respond(Ok(self.open_job())),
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
            "ui.overlay_wait" => self.wait(),
            "buffer.open" => ScriptReply::Respond(self.buffers.open(params)),
            "buffer.get_lines" => ScriptReply::Respond(self.buffers.get_lines(params)),
            "buffer.apply_edit" => ScriptReply::Respond(self.buffers.apply_edit(params)),
            "window.list" => ScriptReply::Respond(self.list_windows()),
            "window.focus" => ScriptReply::Respond(self.focus(params)),
            "editor.set_cursor" => ScriptReply::Respond(self.set_cursor(params)),
            _ => return None,
        })
    }

    fn open_job(&mut self) -> Value {
        let job = self.next_job;
        self.next_job += 1;
        json!({ "job": job })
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

    fn update_progress(&mut self) -> Value {
        self.progress_updates += 1;
        let canceled = self
            .progress_cancel_at
            .is_some_and(|at| self.progress_updates >= at);
        json!({ "canceled": canceled })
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
        self.waiting = false;
        Ok(Value::Null)
    }

    fn wait(&mut self) -> ScriptReply {
        if !self.overlay_open {
            return ScriptReply::Respond(Err(RpcError::new(
                OVERLAY_NOT_FOUND,
                "overlay is closed",
            )));
        }
        if self.waiting {
            return ScriptReply::Respond(Err(RpcError::new(
                UI_BUSY,
                "overlay already has a waiting request",
            )));
        }
        if let Some(event) = self.overlay_events.pop_front() {
            return ScriptReply::Respond(Ok(event));
        }
        self.waiting = true;
        ScriptReply::Hold
    }

    fn set_cursor(&self, params: &Value) -> Result<Value, RpcError> {
        Ok(json!({
            "buffer": self.buffers.last_buffer(),
            "revision": 1,
            "path": self.buffers.last_path(),
            "language": null,
            "mode": "normal",
            "cursor": params["cursor"],
            "selection": null,
            "text": null,
        }))
    }

    fn list_windows(&self) -> Result<Value, RpcError> {
        Ok(json!([{
            "window": INACTIVE_WINDOW_ID,
            "buffer": self.buffers.last_buffer(),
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
            "buffer": self.buffers.last_buffer(),
            "active": true,
            "width": WINDOW_WIDTH,
            "height": WINDOW_HEIGHT,
        }))
    }

    pub(crate) fn push_event(&mut self, event: Value) -> bool {
        if event["kind"].as_str() == Some("closed") {
            self.overlay_open = false;
        }
        if self.waiting {
            self.waiting = false;
            true
        } else {
            self.overlay_events.push_back(event);
            false
        }
    }
}
