use serde_json::{json, Value};

use kawi_plugin::RpcError;

#[cfg(feature = "wasm")]
use super::super::super::scenario::SurroundAction;

const BUFFER_ID: u64 = 1;
const INITIAL_REVISION: u64 = 7;
const APPLIED_REVISION: u64 = 8;
const LINE_TEXT: &str = "foo";
#[cfg(feature = "wasm")]
const MODE_NORMAL: &str = "normal";
const MODE_VISUAL: &str = "visual";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pos {
    line: u64,
    byte_column: u64,
}

impl Pos {
    const fn new(line: u64, byte_column: u64) -> Self {
        Self { line, byte_column }
    }

    fn parse(value: &Value) -> Result<Self, RpcError> {
        let line = value
            .get("line")
            .and_then(Value::as_u64)
            .ok_or_else(|| RpcError::invalid_params("position is missing line"))?;
        let byte_column = value
            .get("byte_column")
            .and_then(Value::as_u64)
            .ok_or_else(|| RpcError::invalid_params("position is missing byte_column"))?;
        Ok(Self::new(line, byte_column))
    }

    fn value(self) -> Value {
        json!({ "line": self.line, "byte_column": self.byte_column })
    }
}

pub(crate) struct SurroundScript {
    mode: &'static str,
    cursor: Pos,
    selection: Option<(Pos, Pos)>,
    line_stale_revision: bool,
    line_wrong_buffer: bool,
    line_wrong_start: bool,
    apply_stale: bool,
    apply_invalid_position: bool,
    fail_selection_restore: bool,
    applied_revision: Option<u64>,
}

impl SurroundScript {
    #[cfg(feature = "wasm")]
    pub(crate) fn new(action: SurroundAction) -> Self {
        let visual = matches!(
            action,
            SurroundAction::ReversedSelectionRestore | SurroundAction::RestoreSelectionFailed
        );
        Self {
            mode: if visual { MODE_VISUAL } else { MODE_NORMAL },
            cursor: Pos::new(0, 0),
            selection: visual.then_some((Pos::new(0, 0), Pos::new(0, 3))),
            line_stale_revision: action == SurroundAction::StaleLineRevision,
            line_wrong_buffer: action == SurroundAction::MismatchedLineBuffer,
            line_wrong_start: action == SurroundAction::MismatchedLineStart,
            apply_stale: action == SurroundAction::ApplyStale,
            apply_invalid_position: action == SurroundAction::ApplyInvalidPosition,
            fail_selection_restore: action == SurroundAction::RestoreSelectionFailed,
            applied_revision: None,
        }
    }

    pub(crate) fn reply(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "command.register" => Ok(registered_command(params)),
            "keymap.set" => Ok(Value::Null),
            "editor.get_state" => {
                Ok(self.state(INITIAL_REVISION, self.mode, self.cursor, self.selection))
            }
            "editor.get_lines" => Ok(self.line_range(params)),
            "editor.set_cursor" => self.set_cursor(params),
            "editor.apply_edit" => self.apply_edit(params),
            "editor.set_selection" => self.set_selection(params),
            _ => return None,
        })
    }

    fn line_range(&self, params: &Value) -> Value {
        let start_line = params
            .get("start_line")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let buffer = if self.line_wrong_buffer {
            BUFFER_ID + 1
        } else {
            BUFFER_ID
        };
        let revision = if self.line_stale_revision {
            INITIAL_REVISION - 1
        } else {
            INITIAL_REVISION
        };
        let returned_start = if self.line_wrong_start {
            start_line + 1
        } else {
            start_line
        };
        json!({
            "buffer": buffer,
            "revision": revision,
            "start_line": returned_start,
            "lines": [LINE_TEXT],
        })
    }

    fn set_cursor(&self, params: &Value) -> Result<Value, RpcError> {
        let value = params
            .get("cursor")
            .ok_or_else(|| RpcError::invalid_params("cursor is required"))?;
        let cursor = Pos::parse(value)?;
        match self.applied_revision {
            Some(revision) => Ok(self.state(revision, self.mode, cursor, None)),
            None => Ok(self.state(INITIAL_REVISION, self.mode, cursor, self.selection)),
        }
    }

    fn apply_edit(&mut self, params: &Value) -> Result<Value, RpcError> {
        if self.apply_stale {
            let revision = params
                .get("revision")
                .and_then(Value::as_u64)
                .unwrap_or(INITIAL_REVISION);
            return Err(RpcError::stale_revision(revision, APPLIED_REVISION));
        }
        if self.apply_invalid_position {
            return Err(RpcError::invalid_position("edit position is out of range"));
        }
        self.applied_revision = Some(APPLIED_REVISION);
        Ok(json!({ "revision": APPLIED_REVISION }))
    }

    fn set_selection(&self, params: &Value) -> Result<Value, RpcError> {
        if self.fail_selection_restore {
            return Err(RpcError::invalid_position("selection restore failed"));
        }
        let selection = params
            .get("selection")
            .filter(|value| value.is_object())
            .ok_or_else(|| RpcError::invalid_params("selection is required"))?;
        let start = selection
            .get("start")
            .ok_or_else(|| RpcError::invalid_params("selection is missing start"))?;
        let end = selection
            .get("end")
            .ok_or_else(|| RpcError::invalid_params("selection is missing end"))?;
        let anchor = Pos::parse(start)?;
        let head = Pos::parse(end)?;
        let ordered = if anchor <= head {
            (anchor, head)
        } else {
            (head, anchor)
        };
        let revision = self.applied_revision.unwrap_or(INITIAL_REVISION);
        Ok(self.state(revision, MODE_VISUAL, head, Some(ordered)))
    }

    fn state(
        &self,
        revision: u64,
        mode: &str,
        cursor: Pos,
        selection: Option<(Pos, Pos)>,
    ) -> Value {
        let selection = match selection {
            Some((start, end)) => json!({
                "start": start.value(),
                "end": end.value(),
            }),
            None => Value::Null,
        };
        json!({
            "buffer": BUFFER_ID,
            "revision": revision,
            "path": "/tmp/conformance.rs",
            "language": "rust",
            "mode": mode,
            "cursor": cursor.value(),
            "selection": selection,
            "text": null,
        })
    }
}

fn registered_command(params: &Value) -> Value {
    let id = params["id"].as_str().unwrap_or_default();
    json!({
        "id": id,
        "name": format!("surround.{id}"),
        "title": params["title"],
        "description": params["description"].as_str().unwrap_or_default(),
        "aliases": params["aliases"],
    })
}
