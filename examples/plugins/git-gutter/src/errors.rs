use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{error_kind, ErrorKind, INVALID_PARAMS};

pub fn invalid(message: impl Into<String>) -> Error {
    Error {
        code: INVALID_PARAMS,
        message: message.into(),
        capability: None,
    }
}

pub fn is_denied(error: &Error) -> bool {
    error_kind(error) == ErrorKind::CapabilityDenied
}

pub fn is_closed_job(error: &Error) -> bool {
    matches!(
        error_kind(error),
        ErrorKind::JobClosed | ErrorKind::JobNotFound
    )
}
