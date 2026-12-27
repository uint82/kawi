mod accept;
mod cleanup;
mod denied;
mod support;

use serde_json::Value;

use kawi_plugin::{Capability, PluginError};

use super::super::super::harness::ConformanceHost;
use super::super::super::scenario::{FuzzyAction, Scenario};

use accept::{
    accept_focus, job_failed_keeps_rows, pending_job_first, pending_overlay_first,
    stale_query_accept,
};
use cleanup::{close_listing, truncated_listing};
use denied::{
    buffer_open_denied, focus_failed, job_denied, overlay_denied, spawn_denied,
    window_lookup_denied,
};

pub(crate) fn run_fuzzy(
    host: &ConformanceHost,
    scenario: &Scenario,
    action: FuzzyAction,
) -> Result<Value, PluginError> {
    host.activate_ready();
    revoke_denied_capability(host, scenario, action);
    match action {
        FuzzyAction::AcceptFocus => accept_focus(host),
        FuzzyAction::Close(close) => close_listing(host, close),
        FuzzyAction::PendingOverlayFirst => pending_overlay_first(host),
        FuzzyAction::PendingJobFirst => pending_job_first(host),
        FuzzyAction::StaleQueryAccept => stale_query_accept(host),
        FuzzyAction::TruncatedListing => truncated_listing(host),
        FuzzyAction::JobFailedKeepsRows => job_failed_keeps_rows(host),
        FuzzyAction::JobDenied => job_denied(host),
        FuzzyAction::SpawnDenied => spawn_denied(host),
        FuzzyAction::OverlayDenied => overlay_denied(host),
        FuzzyAction::BufferOpenDenied => buffer_open_denied(host),
        FuzzyAction::WindowLookupDenied => window_lookup_denied(host),
        FuzzyAction::FocusFailed => focus_failed(host),
    }
}

fn revoke_denied_capability(host: &ConformanceHost, scenario: &Scenario, action: FuzzyAction) {
    let denied = match action {
        FuzzyAction::SpawnDenied => Some(Capability::ProcessSpawn),
        FuzzyAction::OverlayDenied => Some(Capability::UiOverlay),
        FuzzyAction::BufferOpenDenied => Some(Capability::EditorBuffersWrite),
        FuzzyAction::WindowLookupDenied => Some(Capability::EditorWindows),
        _ => None,
    };
    let Some(denied) = denied else {
        return;
    };
    let grants = scenario
        .grants
        .iter()
        .copied()
        .filter(|capability| *capability != denied)
        .collect::<Vec<_>>();
    host.set_grants(&grants);
}
