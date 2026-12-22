mod apply;
mod cache;
mod events;
mod resolve;
mod rows;
mod session;
mod ui;

#[cfg(test)]
#[path = "preview_mouse_tests.rs"]
mod preview_mouse_tests;

pub(crate) use cache::SymbolCache;
pub(crate) use events::handle_event;
pub(in crate::app) use session::SymbolPreviewContext;
pub(crate) use session::SymbolSession;

use std::path::PathBuf;
use std::time::Duration;

const WORKSPACE_DEBOUNCE: Duration = Duration::from_millis(120);
const RESOLVING: &str = "Resolving symbol...";
const NO_LOCATION: &str = "Symbol has no location";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SymbolMode {
    Document,
    Workspace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SymbolJump {
    pub(super) path: PathBuf,
    pub(super) line: usize,
    pub(super) column: usize,
}

pub(super) enum SymbolKeyOutcome {
    Consumed,
    Jump(SymbolJump),
    Closed,
}
