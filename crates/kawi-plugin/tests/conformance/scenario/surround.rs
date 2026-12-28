#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurroundAction {
    AddNormal,
    ReversedSelectionRestore,
    StaleLineRevision,
    MismatchedLineBuffer,
    MismatchedLineStart,
    ControlDenied,
    WriteDenied,
    ApplyStale,
    ApplyInvalidPosition,
    RestoreSelectionFailed,
}

pub(crate) const SURROUND_METHODS: &[&str] = &[
    "editor.get_state",
    "editor.get_lines",
    "editor.set_cursor",
    "editor.apply_edit",
    "editor.set_selection",
];
