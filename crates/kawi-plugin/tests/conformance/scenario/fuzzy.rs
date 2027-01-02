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
    GrepAccept,
    GrepReplaceQuery,
    GrepNoMatches,
    GrepSearchFailed,
    GrepMatchChanged,
    GrepMatchMissing,
    GrepReadDenied,
    GrepControlDenied,
    GrepSpawnDenied,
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
    "buffer.get_lines",
    "window.list",
    "window.focus",
    "editor.set_cursor",
    "ui.overlay_open",
    "ui.overlay_update",
    "ui.overlay_wait",
    "ui.overlay_close",
];
