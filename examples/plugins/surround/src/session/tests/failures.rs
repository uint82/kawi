use kawi_plugin_sdk::{
    CAPABILITY_DENIED, INVALID_PARAMS, INVALID_POSITION, PLUGIN_ERROR, STALE_REVISION,
};

use super::super::failure::{capability_or, plan_failure, write_failure, Failure};
use super::super::verify::validate_line_reply;
use super::{host_error, line_range, position, state};
use crate::plan::PlanError;
use crate::target::TargetError;

#[test]
fn maps_target_failures_to_static_classes() {
    assert_eq!(
        plan_failure(PlanError::Target(TargetError::NoWord)),
        Failure::NoWord
    );
    assert_eq!(
        plan_failure(PlanError::Target(TargetError::EmptySelection)),
        Failure::EmptySelection
    );
    for error in [
        TargetError::MissingLine,
        TargetError::InvalidPosition,
        TargetError::ReversedSelection,
    ] {
        assert_eq!(plan_failure(PlanError::Target(error)), Failure::InvalidRead);
    }
}

#[test]
fn maps_plan_failures_to_static_classes() {
    assert_eq!(
        plan_failure(PlanError::MissingSelection),
        Failure::EmptySelection
    );
    assert_eq!(plan_failure(PlanError::NoPair), Failure::NoPair);
    assert_eq!(plan_failure(PlanError::SameFamily), Failure::SameFamily);
    assert_eq!(plan_failure(PlanError::InvalidEdits), Failure::InvalidPlan);
}

#[test]
fn capability_denial_overrides_the_operation_fallback() {
    assert_eq!(
        capability_or(&host_error(CAPABILITY_DENIED), Failure::InvalidRead),
        Failure::CapabilityDenied
    );
}

#[test]
fn other_read_errors_use_the_operation_fallback() {
    assert_eq!(
        capability_or(&host_error(INVALID_POSITION), Failure::ControlProbe),
        Failure::ControlProbe
    );
}

#[test]
fn write_errors_distinguish_denial_stale_and_failure() {
    assert_eq!(
        write_failure(&host_error(CAPABILITY_DENIED)),
        Failure::CapabilityDenied
    );
    assert_eq!(
        write_failure(&host_error(STALE_REVISION)),
        Failure::StaleRevision
    );
    assert_eq!(
        write_failure(&host_error(INVALID_POSITION)),
        Failure::WriteFailed
    );
}

#[test]
fn accepts_a_matching_single_line_reply() {
    let state = state("normal", position(0, 0), None);
    let reply = line_range(7, 11, 2, &["alpha"]);
    assert_eq!(
        validate_line_reply(&state, 2, reply),
        Ok("alpha".to_string())
    );
}

#[test]
fn rejects_line_replies_with_a_mismatched_header() {
    let state = state("normal", position(0, 0), None);
    for reply in [
        line_range(8, 11, 2, &["alpha"]),
        line_range(7, 12, 2, &["alpha"]),
        line_range(7, 11, 3, &["alpha"]),
    ] {
        assert_eq!(
            validate_line_reply(&state, 2, reply),
            Err(Failure::InvalidRead)
        );
    }
}

#[test]
fn rejects_line_replies_without_exactly_one_line() {
    let state = state("normal", position(0, 0), None);
    for reply in [
        line_range(7, 11, 2, &[]),
        line_range(7, 11, 2, &["alpha", "beta"]),
    ] {
        assert_eq!(
            validate_line_reply(&state, 2, reply),
            Err(Failure::InvalidRead)
        );
    }
}

#[test]
fn every_failure_has_a_static_message_and_code() {
    let cases = [
        (
            Failure::UnsupportedMode,
            INVALID_PARAMS,
            "Surround: unsupported mode",
        ),
        (
            Failure::NoWord,
            INVALID_PARAMS,
            "Surround: no word under cursor",
        ),
        (
            Failure::EmptySelection,
            INVALID_PARAMS,
            "Surround: no content selected",
        ),
        (
            Failure::NoPair,
            INVALID_PARAMS,
            "Surround: no matching delimiter pair",
        ),
        (
            Failure::SameFamily,
            INVALID_PARAMS,
            "Surround: pair already uses that delimiter",
        ),
        (
            Failure::StaleRevision,
            STALE_REVISION,
            "Surround: buffer changed before the edit",
        ),
        (
            Failure::CapabilityDenied,
            CAPABILITY_DENIED,
            "Surround: required editor permission was denied",
        ),
        (
            Failure::InvalidRead,
            PLUGIN_ERROR,
            "Surround: invalid or oversized editor read",
        ),
        (
            Failure::ControlProbe,
            PLUGIN_ERROR,
            "Surround: cursor control check failed",
        ),
        (
            Failure::WriteFailed,
            PLUGIN_ERROR,
            "Surround: could not apply the edit",
        ),
        (
            Failure::RestoreFailed,
            PLUGIN_ERROR,
            "Surround: applied, but restoration failed",
        ),
        (
            Failure::InvalidPlan,
            PLUGIN_ERROR,
            "Surround: could not build the edit",
        ),
    ];
    for (failure, code, message) in cases {
        let error = failure.into_error();
        assert_eq!(error.code, code, "{message}");
        assert_eq!(error.message, message);
        assert!(error.capability.is_none());
    }
}
