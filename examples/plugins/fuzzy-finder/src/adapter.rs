//! Lister commands and the policy for moving to the next one.
//!
//! The host does not expose the target platform, and spawn failures arrive as
//! one coarse error code. Keeping the probe order and retry rules here stops
//! platform guesses from spreading into the session.

pub const WORKSPACE_DIR: &str = "$WORKSPACE";

/// How an adapter terminates records on stdout.
///
/// `where` uses CRLF records; the Unix tools emit NUL-delimited paths so
/// newlines and spaces in filenames survive parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Nul,
    CrLf,
}

/// One external command with fixed arguments. Running without a shell keeps
/// filenames and argument values out of shell quoting entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adapter {
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub framing: Framing,
}

/// Probe order for enumerating files. Native listers come first; `where` is
/// the Windows fallback after `find` resolves to a tool with different flags.
pub const ADAPTERS: &[Adapter] = &[
    Adapter {
        command: "rg",
        args: &["--files", "--color", "never", "--null"],
        framing: Framing::Nul,
    },
    Adapter {
        command: "fd",
        args: &["--type", "f", "--color", "never", "--print0"],
        framing: Framing::Nul,
    },
    Adapter {
        command: "fdfind",
        args: &["--type", "f", "--color", "never", "--print0"],
        framing: Framing::Nul,
    },
    Adapter {
        command: "find",
        args: &[".", "-type", "f", "-not", "-path", "*/.*", "-print0"],
        framing: Framing::Nul,
    },
    Adapter {
        command: "where",
        args: &["/r", ".", "*"],
        framing: Framing::CrLf,
    },
];

/// Spawn failures that the plugin can tell apart from host RPC errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnError {
    InvalidParams,
    CapabilityDenied,
    JobLimit,
    Other,
}

/// The final state of one adapter attempt, after its candidates were stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterOutcome {
    SpawnFailed(SpawnError),
    Exited { success: bool },
    IntermediateFailure,
    Cancelled,
}

/// What the session should do with the job and overlay after an attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterAction {
    Finish,
    TryNext,
    StopFailure,
    StopCancelled,
}

/// Decide whether to finish, try the next lister, or stop with a failure.
///
/// Retrying is only safe before any candidate exists. `INVALID_PARAMS` can
/// mean a missing command or a Windows tool rejecting POSIX flags, so both
/// collapse into the same retry path. Once candidates exist, a later failure
/// must preserve them instead of restarting with another lister.
pub fn choose_action(outcome: AdapterOutcome, has_candidates: bool) -> AdapterAction {
    match outcome {
        AdapterOutcome::SpawnFailed(SpawnError::InvalidParams) if !has_candidates => {
            AdapterAction::TryNext
        }
        AdapterOutcome::SpawnFailed(_) => AdapterAction::StopFailure,
        AdapterOutcome::Exited { success: true } => AdapterAction::Finish,
        AdapterOutcome::Exited { success: false } if !has_candidates => AdapterAction::TryNext,
        AdapterOutcome::Exited { success: false } => AdapterAction::StopFailure,
        AdapterOutcome::IntermediateFailure => AdapterAction::StopFailure,
        AdapterOutcome::Cancelled => AdapterAction::StopCancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        choose_action, AdapterAction, AdapterOutcome, Framing, SpawnError, ADAPTERS, WORKSPACE_DIR,
    };

    #[test]
    fn adapters_are_ordered_with_static_arguments() {
        let commands: Vec<_> = ADAPTERS
            .iter()
            .map(|adapter| (adapter.command, adapter.args))
            .collect();
        assert_eq!(
            commands,
            vec![
                ("rg", &["--files", "--color", "never", "--null"][..]),
                ("fd", &["--type", "f", "--color", "never", "--print0"][..]),
                (
                    "fdfind",
                    &["--type", "f", "--color", "never", "--print0"][..]
                ),
                (
                    "find",
                    &[".", "-type", "f", "-not", "-path", "*/.*", "-print0"][..]
                ),
                ("where", &["/r", ".", "*"][..]),
            ]
        );
    }

    #[test]
    fn only_where_uses_crlf_framing() {
        let framings: Vec<_> = ADAPTERS.iter().map(|adapter| adapter.framing).collect();
        assert_eq!(
            framings,
            vec![
                Framing::Nul,
                Framing::Nul,
                Framing::Nul,
                Framing::Nul,
                Framing::CrLf,
            ]
        );
    }

    #[test]
    fn workspace_is_the_job_directory() {
        assert_eq!(WORKSPACE_DIR, "$WORKSPACE");
    }

    #[test]
    fn invalid_params_retries_only_without_candidates() {
        let outcome = AdapterOutcome::SpawnFailed(SpawnError::InvalidParams);
        assert_eq!(choose_action(outcome, false), AdapterAction::TryNext);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn denied_spawns_never_retry() {
        let outcome = AdapterOutcome::SpawnFailed(SpawnError::CapabilityDenied);
        assert_eq!(choose_action(outcome, false), AdapterAction::StopFailure);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn limit_spawns_never_retry() {
        let outcome = AdapterOutcome::SpawnFailed(SpawnError::JobLimit);
        assert_eq!(choose_action(outcome, false), AdapterAction::StopFailure);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn other_spawn_errors_never_retry() {
        let outcome = AdapterOutcome::SpawnFailed(SpawnError::Other);
        assert_eq!(choose_action(outcome, false), AdapterAction::StopFailure);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn successful_exit_finishes_even_when_empty() {
        let outcome = AdapterOutcome::Exited { success: true };
        assert_eq!(choose_action(outcome, false), AdapterAction::Finish);
        assert_eq!(choose_action(outcome, true), AdapterAction::Finish);
    }

    #[test]
    fn unsuccessful_exit_retries_only_without_candidates() {
        let outcome = AdapterOutcome::Exited { success: false };
        assert_eq!(choose_action(outcome, false), AdapterAction::TryNext);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn intermediate_failure_preserves_candidates() {
        let outcome = AdapterOutcome::IntermediateFailure;
        assert_eq!(choose_action(outcome, false), AdapterAction::StopFailure);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopFailure);
    }

    #[test]
    fn cancellation_stops_without_retrying() {
        let outcome = AdapterOutcome::Cancelled;
        assert_eq!(choose_action(outcome, false), AdapterAction::StopCancelled);
        assert_eq!(choose_action(outcome, true), AdapterAction::StopCancelled);
    }
}
