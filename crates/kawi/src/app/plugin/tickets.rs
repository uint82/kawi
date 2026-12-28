pub(crate) type TicketId = u64;

#[derive(Debug, Clone)]
pub(super) struct TrackedInvocation {
    pub(super) plugin: String,
    pub(super) command: String,
    pub(super) tickets: Vec<TicketId>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum DropReason {
    QueueWait,
    Unavailable,
    Restarted,
    Stopped,
}

impl DropReason {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::QueueWait => "queue wait exceeded",
            Self::Unavailable => "plugin unavailable",
            Self::Restarted => "plugin restarted",
            Self::Stopped => "plugin stopped",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TicketFailure {
    pub(crate) plugin: String,
    pub(crate) command: String,
    pub(crate) tickets: Vec<TicketId>,
    pub(crate) reason: DropReason,
}
