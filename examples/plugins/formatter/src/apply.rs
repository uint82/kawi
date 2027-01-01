use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{editor_read, editor_write, error_kind, ErrorKind};

use crate::diff;
use crate::eligibility::BufferSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Applied,
    Conflict,
    Failed,
}

pub fn active_matches(snapshot: &BufferSnapshot) -> Result<bool, Error> {
    let state = match editor_read::get_state(false) {
        Ok(state) => state,
        Err(error) if error_kind(&error) == ErrorKind::BufferNotActive => return Ok(false),
        Err(error) => return Err(error),
    };
    Ok(matches(snapshot, state.buffer, state.revision))
}

pub fn matches(snapshot: &BufferSnapshot, buffer: u64, revision: u64) -> bool {
    snapshot.buffer == buffer && snapshot.revision == revision
}

pub fn apply_formatted(snapshot: &BufferSnapshot, formatted: &str) -> Outcome {
    let edits = diff::edits(&snapshot.text, formatted);
    if edits.is_empty() {
        return Outcome::Unchanged;
    }
    match editor_write::apply_edit(snapshot.buffer, snapshot.revision, &edits) {
        Ok(_) => Outcome::Applied,
        Err(error) if error_kind(&error) == ErrorKind::StaleRevision => Outcome::Conflict,
        Err(_) => Outcome::Failed,
    }
}
