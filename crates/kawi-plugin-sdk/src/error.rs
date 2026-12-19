use crate::types::Error;

pub const PARSE_ERROR: i32 = -32700;
pub const INVALID_REQUEST: i32 = -32600;
pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INVALID_PARAMS: i32 = -32602;
pub const INTERNAL_ERROR: i32 = -32603;
pub const PLUGIN_ERROR: i32 = -32000;
pub const STALE_REVISION: i32 = -32010;
pub const INVALID_POSITION: i32 = -32011;
pub const CAPABILITY_DENIED: i32 = -32012;
pub const REQUEST_CANCELED: i32 = -32020;
pub const PLUGIN_UNAVAILABLE: i32 = -32030;
pub const UI_BUSY: i32 = -32040;
pub const PROGRESS_NOT_FOUND: i32 = -32041;
pub const UI_LIMIT: i32 = -32042;
pub const JOB_NOT_FOUND: i32 = -32050;
pub const JOB_LIMIT: i32 = -32051;
pub const JOB_CLOSED: i32 = -32052;
pub const JOB_QUEUE_FULL: i32 = -32053;
pub const PANEL_NOT_FOUND: i32 = -32060;
pub const OVERLAY_NOT_FOUND: i32 = -32061;
pub const TASK_NOT_FOUND: i32 = -32062;
pub const TASK_LIMIT: i32 = -32063;
pub const TASK_START_FAILED: i32 = -32064;
pub const BUFFER_NOT_FOUND: i32 = -32070;
pub const BUFFER_NOT_ACTIVE: i32 = -32071;
pub const WINDOW_NOT_FOUND: i32 = -32072;
pub const LAST_WINDOW: i32 = -32073;
pub const OPTION_NOT_FOUND: i32 = -32074;
pub const MODE_NOT_SUPPORTED: i32 = -32075;
pub const BUFFER_MODIFIED: i32 = -32076;
pub const BUFFER_NOT_OWNED: i32 = -32077;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Parse,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
    Plugin,
    StaleRevision,
    InvalidPosition,
    CapabilityDenied,
    Busy,
    ProgressNotFound,
    UiLimit,
    JobNotFound,
    JobLimit,
    JobClosed,
    JobQueueFull,
    PanelNotFound,
    OverlayNotFound,
    TaskNotFound,
    TaskLimit,
    TaskStartFailed,
    BufferNotFound,
    BufferNotActive,
    WindowNotFound,
    LastWindow,
    OptionNotFound,
    ModeNotSupported,
    BufferModified,
    BufferNotOwned,
    RequestCanceled,
    Unavailable,
    Other,
}

pub fn error_kind(error: &Error) -> ErrorKind {
    match error.code {
        PARSE_ERROR => ErrorKind::Parse,
        INVALID_REQUEST => ErrorKind::InvalidRequest,
        METHOD_NOT_FOUND => ErrorKind::MethodNotFound,
        INVALID_PARAMS => ErrorKind::InvalidParams,
        INTERNAL_ERROR => ErrorKind::Internal,
        PLUGIN_ERROR => ErrorKind::Plugin,
        STALE_REVISION => ErrorKind::StaleRevision,
        INVALID_POSITION => ErrorKind::InvalidPosition,
        CAPABILITY_DENIED => ErrorKind::CapabilityDenied,
        UI_BUSY => ErrorKind::Busy,
        PROGRESS_NOT_FOUND => ErrorKind::ProgressNotFound,
        UI_LIMIT => ErrorKind::UiLimit,
        JOB_NOT_FOUND => ErrorKind::JobNotFound,
        JOB_LIMIT => ErrorKind::JobLimit,
        JOB_CLOSED => ErrorKind::JobClosed,
        JOB_QUEUE_FULL => ErrorKind::JobQueueFull,
        PANEL_NOT_FOUND => ErrorKind::PanelNotFound,
        OVERLAY_NOT_FOUND => ErrorKind::OverlayNotFound,
        TASK_NOT_FOUND => ErrorKind::TaskNotFound,
        TASK_LIMIT => ErrorKind::TaskLimit,
        TASK_START_FAILED => ErrorKind::TaskStartFailed,
        BUFFER_NOT_FOUND => ErrorKind::BufferNotFound,
        BUFFER_NOT_ACTIVE => ErrorKind::BufferNotActive,
        WINDOW_NOT_FOUND => ErrorKind::WindowNotFound,
        LAST_WINDOW => ErrorKind::LastWindow,
        OPTION_NOT_FOUND => ErrorKind::OptionNotFound,
        MODE_NOT_SUPPORTED => ErrorKind::ModeNotSupported,
        BUFFER_MODIFIED => ErrorKind::BufferModified,
        BUFFER_NOT_OWNED => ErrorKind::BufferNotOwned,
        REQUEST_CANCELED => ErrorKind::RequestCanceled,
        PLUGIN_UNAVAILABLE => ErrorKind::Unavailable,
        _ => ErrorKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: i32) -> Error {
        Error {
            code,
            message: String::new(),
            capability: None,
        }
    }

    #[test]
    fn maps_host_error_codes() {
        assert_eq!(error_kind(&error(STALE_REVISION)), ErrorKind::StaleRevision);
        assert_eq!(
            error_kind(&error(CAPABILITY_DENIED)),
            ErrorKind::CapabilityDenied
        );
        assert_eq!(error_kind(&error(UI_BUSY)), ErrorKind::Busy);
        assert_eq!(
            error_kind(&error(PROGRESS_NOT_FOUND)),
            ErrorKind::ProgressNotFound
        );
        assert_eq!(error_kind(&error(UI_LIMIT)), ErrorKind::UiLimit);
        assert_eq!(error_kind(&error(JOB_NOT_FOUND)), ErrorKind::JobNotFound);
        assert_eq!(error_kind(&error(JOB_LIMIT)), ErrorKind::JobLimit);
        assert_eq!(error_kind(&error(JOB_CLOSED)), ErrorKind::JobClosed);
        assert_eq!(error_kind(&error(JOB_QUEUE_FULL)), ErrorKind::JobQueueFull);
        assert_eq!(
            error_kind(&error(PANEL_NOT_FOUND)),
            ErrorKind::PanelNotFound
        );
        assert_eq!(
            error_kind(&error(OVERLAY_NOT_FOUND)),
            ErrorKind::OverlayNotFound
        );
        assert_eq!(error_kind(&error(TASK_NOT_FOUND)), ErrorKind::TaskNotFound);
        assert_eq!(error_kind(&error(TASK_LIMIT)), ErrorKind::TaskLimit);
        assert_eq!(
            error_kind(&error(TASK_START_FAILED)),
            ErrorKind::TaskStartFailed
        );
        assert_eq!(
            error_kind(&error(BUFFER_NOT_ACTIVE)),
            ErrorKind::BufferNotActive
        );
        assert_eq!(
            error_kind(&error(MODE_NOT_SUPPORTED)),
            ErrorKind::ModeNotSupported
        );
        assert_eq!(
            error_kind(&error(BUFFER_MODIFIED)),
            ErrorKind::BufferModified
        );
        assert_eq!(
            error_kind(&error(BUFFER_NOT_OWNED)),
            ErrorKind::BufferNotOwned
        );
        assert_eq!(error_kind(&error(42)), ErrorKind::Other);
    }
}
