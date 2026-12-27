use kawi_plugin::Capability;

use super::super::{
    Action, Behavior, Expected, FuzzyAction, FuzzyClose, Group, Scenario, FUZZY_METHODS,
};

const ALL_GRANTS: &[Capability] = &[
    Capability::EditorCommands,
    Capability::EditorKeymaps,
    Capability::UiMessage,
    Capability::UiOverlay,
    Capability::ProcessSpawn,
    Capability::FsRead,
    Capability::EditorBuffersWrite,
    Capability::EditorWindows,
];

const fn row(id: &'static str, grants: &'static [Capability], action: FuzzyAction) -> Scenario {
    Scenario {
        id,
        group: Group::Fuzzy,
        behavior: Behavior::FuzzyFinder,
        grants,
        action: Action::Fuzzy(action),
        expected: Expected::Success,
        covers_methods: FUZZY_METHODS,
        covers_events: &[],
    }
}

pub(crate) const ROWS: &[Scenario] = &[
    row("fuzzy.accept_focus", ALL_GRANTS, FuzzyAction::AcceptFocus),
    row(
        "fuzzy.close_escape",
        ALL_GRANTS,
        FuzzyAction::Close(FuzzyClose::Escape),
    ),
    row(
        "fuzzy.close_command",
        ALL_GRANTS,
        FuzzyAction::Close(FuzzyClose::Command),
    ),
    row(
        "fuzzy.close_focus_lost",
        ALL_GRANTS,
        FuzzyAction::Close(FuzzyClose::FocusLost),
    ),
    row(
        "fuzzy.close_plugin",
        ALL_GRANTS,
        FuzzyAction::Close(FuzzyClose::Plugin),
    ),
    row(
        "fuzzy.pending_overlay_first",
        ALL_GRANTS,
        FuzzyAction::PendingOverlayFirst,
    ),
    row(
        "fuzzy.pending_job_first",
        ALL_GRANTS,
        FuzzyAction::PendingJobFirst,
    ),
    row(
        "fuzzy.stale_query_accept",
        ALL_GRANTS,
        FuzzyAction::StaleQueryAccept,
    ),
    row(
        "fuzzy.truncated_listing",
        ALL_GRANTS,
        FuzzyAction::TruncatedListing,
    ),
    row(
        "fuzzy.job_failed_keeps_rows",
        ALL_GRANTS,
        FuzzyAction::JobFailedKeepsRows,
    ),
    row("fuzzy.job_denied", ALL_GRANTS, FuzzyAction::JobDenied),
    row("fuzzy.spawn_denied", ALL_GRANTS, FuzzyAction::SpawnDenied),
    row(
        "fuzzy.overlay_denied",
        ALL_GRANTS,
        FuzzyAction::OverlayDenied,
    ),
    row(
        "fuzzy.buffer_open_denied",
        ALL_GRANTS,
        FuzzyAction::BufferOpenDenied,
    ),
    row(
        "fuzzy.window_lookup_denied",
        ALL_GRANTS,
        FuzzyAction::WindowLookupDenied,
    ),
    row("fuzzy.focus_failed", ALL_GRANTS, FuzzyAction::FocusFailed),
];
