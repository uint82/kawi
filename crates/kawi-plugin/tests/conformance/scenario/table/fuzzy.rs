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
    Capability::EditorBuffers,
    Capability::EditorControl,
    Capability::UiPrompt,
    Capability::UiProgress,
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
    row("fuzzy.grep_accept", ALL_GRANTS, FuzzyAction::GrepAccept),
    row(
        "fuzzy.grep_replace_query",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceQuery,
    ),
    row(
        "fuzzy.grep_no_matches",
        ALL_GRANTS,
        FuzzyAction::GrepNoMatches,
    ),
    row(
        "fuzzy.grep_search_failed",
        ALL_GRANTS,
        FuzzyAction::GrepSearchFailed,
    ),
    row(
        "fuzzy.grep_match_changed",
        ALL_GRANTS,
        FuzzyAction::GrepMatchChanged,
    ),
    row(
        "fuzzy.grep_match_missing",
        ALL_GRANTS,
        FuzzyAction::GrepMatchMissing,
    ),
    row(
        "fuzzy.grep_read_denied",
        ALL_GRANTS,
        FuzzyAction::GrepReadDenied,
    ),
    row(
        "fuzzy.grep_control_denied",
        ALL_GRANTS,
        FuzzyAction::GrepControlDenied,
    ),
    row(
        "fuzzy.grep_spawn_denied",
        ALL_GRANTS,
        FuzzyAction::GrepSpawnDenied,
    ),
    row(
        "fuzzy.grep_replace_current",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceCurrent,
    ),
    row(
        "fuzzy.grep_replace_marks",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceMarks,
    ),
    row(
        "fuzzy.grep_replace_all",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceAll,
    ),
    row(
        "fuzzy.grep_replace_all_canceled",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceAllCanceled,
    ),
    row(
        "fuzzy.grep_replace_all_partial",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceAllPartial,
    ),
    row(
        "fuzzy.grep_replace_all_incomplete",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceAllIncomplete,
    ),
    row(
        "fuzzy.grep_replace_all_truncated",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceAllTruncated,
    ),
    row(
        "fuzzy.grep_replace_duplicate",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceDuplicate,
    ),
    row(
        "fuzzy.grep_replace_overlap",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceOverlap,
    ),
    row(
        "fuzzy.grep_replace_denied",
        ALL_GRANTS,
        FuzzyAction::GrepReplaceDenied,
    ),
];
