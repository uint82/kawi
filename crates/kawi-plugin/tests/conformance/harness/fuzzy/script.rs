use std::collections::VecDeque;

use serde_json::{json, Value};

use kawi_plugin::{RpcError, ScriptReply, OVERLAY_NOT_FOUND, UI_BUSY, WINDOW_NOT_FOUND};

#[cfg(feature = "wasm")]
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

pub(crate) struct FuzzyScript {
    overlay_open: bool,
    waiting: bool,
    overlay_events: VecDeque<Value>,
    fail_focus: bool,
    last_buffer: u64,
    last_path: Value,
    lines: Vec<String>,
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
            last_buffer: INITIAL_BUFFER_ID,
            last_path: Value::Null,
            lines: Vec::new(),
            next_job: JOB_ID,
        }
    }

    pub(crate) fn set_fail_focus(&mut self, fail: bool) {
        self.fail_focus = fail;
    }

    pub(crate) fn set_lines(&mut self, lines: Vec<String>) {
        self.lines = lines;
    }

    pub(crate) fn reply(&mut self, method: &str, params: &Value) -> Option<ScriptReply> {
        Some(match method {
            "command.register" => ScriptReply::Respond(self.register_command(params)),
            "keymap.set" => ScriptReply::Respond(self.set_keymap(params)),
            "ui.message" => ScriptReply::Respond(Ok(Value::Null)),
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
            "buffer.open" => ScriptReply::Respond(self.open_buffer(params)),
            "buffer.get_lines" => ScriptReply::Respond(self.get_lines(params)),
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

    fn open_buffer(&mut self, params: &Value) -> Result<Value, RpcError> {
        self.last_buffer = OPENED_BUFFER_ID;
        self.last_path = params["path"].clone();
        Ok(json!({
            "buffer": OPENED_BUFFER_ID,
            "revision": 1,
            "path": params["path"],
            "language": null,
            "modified": false,
            "text": null,
        }))
    }

    fn get_lines(&self, params: &Value) -> Result<Value, RpcError> {
        let start = params["start_line"].as_u64().unwrap_or(0) as usize;
        let count = params["line_count"].as_u64().unwrap_or(0) as usize;
        let lines = self
            .lines
            .iter()
            .skip(start)
            .take(count)
            .cloned()
            .collect::<Vec<_>>();
        Ok(json!({
            "buffer": self.last_buffer,
            "revision": 1,
            "start_line": start,
            "lines": lines,
        }))
    }

    fn set_cursor(&self, params: &Value) -> Result<Value, RpcError> {
        Ok(json!({
            "buffer": self.last_buffer,
            "revision": 1,
            "path": self.last_path,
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
