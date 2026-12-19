use kawi_plugin::{RpcError, OVERLAY_NOT_FOUND, PANEL_NOT_FOUND, PROGRESS_NOT_FOUND, UI_LIMIT};

pub(super) const MAX_UI_HANDLES: usize = 64;
pub(super) const MAX_UI_FOCUS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiHandleKind {
    Prompt,
    Progress,
    Overlay,
    Panel,
}

struct UiHandle {
    id: u64,
    plugin: String,
    kind: UiHandleKind,
}

#[derive(Default)]
pub(super) struct UiHandles {
    next_id: u64,
    entries: Vec<UiHandle>,
}

impl UiHandles {
    pub(super) fn allocate(&mut self, plugin: &str, kind: UiHandleKind) -> Result<u64, RpcError> {
        if self.entries.len() >= MAX_UI_HANDLES {
            return Err(limit_error("UI handle limit reached"));
        }
        let id = self.allocate_id()?;
        self.entries.push(UiHandle {
            id,
            plugin: plugin.to_string(),
            kind,
        });
        Ok(id)
    }

    pub(super) fn validate(
        &self,
        plugin: &str,
        id: u64,
        kind: UiHandleKind,
    ) -> Result<(), RpcError> {
        self.entries
            .iter()
            .any(|handle| handle.id == id && handle.plugin == plugin && handle.kind == kind)
            .then_some(())
            .ok_or_else(|| not_found(kind))
    }

    pub(super) fn release(&mut self, id: u64) {
        self.entries.retain(|handle| handle.id != id);
    }

    pub(super) fn release_plugin(&mut self, plugin: &str) {
        self.entries.retain(|handle| handle.plugin != plugin);
    }

    fn allocate_id(&mut self) -> Result<u64, RpcError> {
        let mut attempts = 0;
        loop {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            if self.entries.iter().all(|handle| handle.id != self.next_id) {
                return Ok(self.next_id);
            }
            attempts += 1;
            if attempts > MAX_UI_HANDLES {
                return Err(limit_error("UI handle generation exhausted"));
            }
        }
    }
}

pub(super) fn kind_not_found(kind: UiHandleKind) -> RpcError {
    not_found(kind)
}

pub(super) fn limit_error(message: &str) -> RpcError {
    RpcError::new(UI_LIMIT, message)
}

fn not_found(kind: UiHandleKind) -> RpcError {
    match kind {
        UiHandleKind::Prompt => RpcError::invalid_params("unknown plugin prompt"),
        UiHandleKind::Progress => RpcError::new(PROGRESS_NOT_FOUND, "unknown plugin progress"),
        UiHandleKind::Overlay => RpcError::new(OVERLAY_NOT_FOUND, "unknown overlay"),
        UiHandleKind::Panel => RpcError::new(PANEL_NOT_FOUND, "unknown panel"),
    }
}
