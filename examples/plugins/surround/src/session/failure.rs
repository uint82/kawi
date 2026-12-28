use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{
    error_kind, ErrorKind, CAPABILITY_DENIED, INVALID_PARAMS, PLUGIN_ERROR, STALE_REVISION,
};

use crate::plan::PlanError;
use crate::target::TargetError;
use crate::{
    CAPABILITY_DENIED_MESSAGE, CONTROL_PROBE_MESSAGE, EMPTY_SELECTION_MESSAGE,
    INVALID_PLAN_MESSAGE, INVALID_READ_MESSAGE, NO_PAIR_MESSAGE, NO_WORD_MESSAGE,
    RESTORE_FAILED_MESSAGE, SAME_FAMILY_MESSAGE, STALE_REVISION_MESSAGE, UNSUPPORTED_MODE_MESSAGE,
    WRITE_FAILED_MESSAGE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    UnsupportedMode,
    NoWord,
    EmptySelection,
    NoPair,
    SameFamily,
    StaleRevision,
    CapabilityDenied,
    InvalidRead,
    ControlProbe,
    WriteFailed,
    RestoreFailed,
    InvalidPlan,
}

pub(super) fn capability_or(error: &Error, fallback: Failure) -> Failure {
    if error_kind(error) == ErrorKind::CapabilityDenied {
        Failure::CapabilityDenied
    } else {
        fallback
    }
}

pub(super) fn write_failure(error: &Error) -> Failure {
    match error_kind(error) {
        ErrorKind::CapabilityDenied => Failure::CapabilityDenied,
        ErrorKind::StaleRevision => Failure::StaleRevision,
        _ => Failure::WriteFailed,
    }
}

pub(super) fn plan_failure(error: PlanError) -> Failure {
    match error {
        PlanError::Target(error) => target_failure(error),
        PlanError::MissingSelection => Failure::EmptySelection,
        PlanError::NoPair => Failure::NoPair,
        PlanError::SameFamily => Failure::SameFamily,
        PlanError::InvalidEdits => Failure::InvalidPlan,
    }
}

fn target_failure(error: TargetError) -> Failure {
    match error {
        TargetError::NoWord => Failure::NoWord,
        TargetError::EmptySelection => Failure::EmptySelection,
        TargetError::MissingLine
        | TargetError::InvalidPosition
        | TargetError::ReversedSelection => Failure::InvalidRead,
    }
}

impl Failure {
    const fn message(self) -> &'static str {
        match self {
            Self::UnsupportedMode => UNSUPPORTED_MODE_MESSAGE,
            Self::NoWord => NO_WORD_MESSAGE,
            Self::EmptySelection => EMPTY_SELECTION_MESSAGE,
            Self::NoPair => NO_PAIR_MESSAGE,
            Self::SameFamily => SAME_FAMILY_MESSAGE,
            Self::StaleRevision => STALE_REVISION_MESSAGE,
            Self::CapabilityDenied => CAPABILITY_DENIED_MESSAGE,
            Self::InvalidRead => INVALID_READ_MESSAGE,
            Self::ControlProbe => CONTROL_PROBE_MESSAGE,
            Self::WriteFailed => WRITE_FAILED_MESSAGE,
            Self::RestoreFailed => RESTORE_FAILED_MESSAGE,
            Self::InvalidPlan => INVALID_PLAN_MESSAGE,
        }
    }

    const fn code(self) -> i32 {
        match self {
            Self::UnsupportedMode
            | Self::NoWord
            | Self::EmptySelection
            | Self::NoPair
            | Self::SameFamily => INVALID_PARAMS,
            Self::StaleRevision => STALE_REVISION,
            Self::CapabilityDenied => CAPABILITY_DENIED,
            Self::InvalidRead
            | Self::ControlProbe
            | Self::WriteFailed
            | Self::RestoreFailed
            | Self::InvalidPlan => PLUGIN_ERROR,
        }
    }

    pub(super) fn into_error(self) -> Error {
        crate::error(self.code(), self.message())
    }
}
