use kawi_plugin::Capability;

use super::super::{Action, Behavior, Expected, Group, Scenario, SurroundAction, SURROUND_METHODS};

const ALL_GRANTS: &[Capability] = &[
    Capability::EditorCommands,
    Capability::EditorKeymaps,
    Capability::EditorRead,
    Capability::EditorWrite,
    Capability::EditorControl,
    Capability::UiMessage,
];

const fn row(
    id: &'static str,
    grants: &'static [Capability],
    action: SurroundAction,
    expected: Expected,
) -> Scenario {
    Scenario {
        id,
        group: Group::Surround,
        behavior: Behavior::Surround,
        grants,
        action: Action::Surround(action),
        expected,
        covers_methods: SURROUND_METHODS,
        covers_events: &[],
    }
}

pub(crate) const ROWS: &[Scenario] = &[
    row(
        "surround.add_normal",
        ALL_GRANTS,
        SurroundAction::AddNormal,
        Expected::Success,
    ),
    row(
        "surround.reversed_selection_restore",
        ALL_GRANTS,
        SurroundAction::ReversedSelectionRestore,
        Expected::Success,
    ),
    row(
        "surround.stale_line_revision",
        ALL_GRANTS,
        SurroundAction::StaleLineRevision,
        Expected::Protocol,
    ),
    row(
        "surround.mismatched_line_buffer",
        ALL_GRANTS,
        SurroundAction::MismatchedLineBuffer,
        Expected::Protocol,
    ),
    row(
        "surround.mismatched_line_start",
        ALL_GRANTS,
        SurroundAction::MismatchedLineStart,
        Expected::Protocol,
    ),
    row(
        "surround.control_denied",
        ALL_GRANTS,
        SurroundAction::ControlDenied,
        Expected::Denied("unknown"),
    ),
    row(
        "surround.write_denied",
        ALL_GRANTS,
        SurroundAction::WriteDenied,
        Expected::Denied("unknown"),
    ),
    row(
        "surround.apply_stale",
        ALL_GRANTS,
        SurroundAction::ApplyStale,
        Expected::Protocol,
    ),
    row(
        "surround.apply_invalid_position",
        ALL_GRANTS,
        SurroundAction::ApplyInvalidPosition,
        Expected::Protocol,
    ),
    row(
        "surround.restore_selection_failed",
        ALL_GRANTS,
        SurroundAction::RestoreSelectionFailed,
        Expected::Protocol,
    ),
];
