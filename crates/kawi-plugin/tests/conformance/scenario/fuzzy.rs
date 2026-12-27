#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FuzzyAction {
    AcceptFocus,
    Close(FuzzyClose),
    PendingOverlayFirst,
    PendingJobFirst,
    StaleQueryAccept,
    TruncatedListing,
    JobFailedKeepsRows,
    JobDenied,
    SpawnDenied,
    OverlayDenied,
    BufferOpenDenied,
    WindowLookupDenied,
    FocusFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FuzzyClose {
    Escape,
    Command,
    FocusLost,
    Plugin,
}

pub(crate) const FUZZY_METHODS: &[&str] = &[
    "command.register",
    "keymap.set",
    "process.open",
    "process.poll",
    "process.status",
    "process.kill",
    "buffer.open",
    "window.list",
    "window.focus",
    "ui.overlay_open",
    "ui.overlay_update",
    "ui.overlay_wait",
    "ui.overlay_close",
];
