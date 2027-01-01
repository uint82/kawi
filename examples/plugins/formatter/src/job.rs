use kawi_plugin_sdk::process_jobs::{self, JobOutput, JobState, JobStatus, JobStream};
use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{error_kind, ErrorKind};

use crate::config::{self, Settings};

pub const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_STDERR_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartFailure {
    Denied,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    Pending,
    Success(String),
    InputFailed,
    Exit {
        state: JobState,
        exit_code: Option<i32>,
        signal: Option<i32>,
        stderr: String,
    },
    OutputLimit,
    Denied,
    Failed,
}

pub struct ActiveJob {
    id: u64,
    stdout: String,
    stderr: String,
    output_bytes: usize,
    write_failed: bool,
}

impl ActiveJob {
    pub fn start(settings: &Settings) -> Result<Self, StartFailure> {
        let id = process_jobs::open_background(&config::build_invocation(settings)).map_err(
            |error| {
                if error_kind(&error) == ErrorKind::CapabilityDenied {
                    StartFailure::Denied
                } else {
                    StartFailure::Failed
                }
            },
        )?;
        Ok(Self {
            id,
            stdout: String::new(),
            stderr: String::new(),
            output_bytes: 0,
            write_failed: false,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn transfer_input(&mut self, text: String) {
        if process_jobs::write(self.id, &text).is_err() {
            self.write_failed = true;
        }
        if process_jobs::close_stdin(self.id).is_err() {
            self.write_failed = true;
        }
    }

    pub fn drain(&mut self) -> Poll {
        let drained = match process_jobs::drain(self.id) {
            Ok(drained) => drained,
            Err(error) if error_kind(&error) == ErrorKind::CapabilityDenied => {
                return Poll::Denied;
            }
            Err(_) => return Poll::Failed,
        };
        for output in drained.output {
            if let Err(poll) = self.collect_output(output) {
                return poll;
            }
        }
        match drained.status {
            Some(status) => self.finish_status(status),
            None => Poll::Pending,
        }
    }

    pub fn stop(&self) -> Result<(), Error> {
        let mut failure = self.kill().err();
        // The kill leaves an exit event behind. Consume it now instead of leaving stale work.
        if let Err(error) = process_jobs::drain(self.id).map(|_| ()) {
            if !is_closed_job(&error) {
                failure.get_or_insert(error);
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(crate) fn collect_output(&mut self, output: JobOutput) -> Result<(), Poll> {
        let Some(total) = self.output_bytes.checked_add(output.data.len()) else {
            return Err(Poll::OutputLimit);
        };
        if output.truncated || total > MAX_OUTPUT_BYTES {
            return Err(Poll::OutputLimit);
        }
        self.output_bytes = total;
        match output.channel {
            JobStream::Stdout => self.stdout.push_str(&output.data),
            JobStream::Stderr => self.push_stderr(&output.data),
        }
        Ok(())
    }

    pub(crate) fn finish_status(&mut self, status: JobStatus) -> Poll {
        let succeeded = matches!(status.state, JobState::Exited)
            && status.exit_code == Some(0)
            && status.signal.is_none();
        if succeeded {
            // rustfmt can reject stdin and still exit cleanly, so let the exit decide.
            return if self.write_failed {
                Poll::InputFailed
            } else {
                Poll::Success(std::mem::take(&mut self.stdout))
            };
        }
        Poll::Exit {
            state: status.state,
            exit_code: status.exit_code,
            signal: status.signal,
            stderr: std::mem::take(&mut self.stderr),
        }
    }

    fn push_stderr(&mut self, data: &str) {
        let room = MAX_STDERR_BYTES.saturating_sub(self.stderr.len());
        if room == 0 {
            return;
        }
        let mut end = room.min(data.len());
        while !data.is_char_boundary(end) {
            end -= 1;
        }
        self.stderr.push_str(&data[..end]);
    }

    fn kill(&self) -> Result<(), Error> {
        process_jobs::kill(self.id).or_else(|error| {
            if is_closed_job(&error) {
                Ok(())
            } else {
                Err(error)
            }
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(id: u64) -> Self {
        Self {
            id,
            stdout: String::new(),
            stderr: String::new(),
            output_bytes: 0,
            write_failed: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_write_failure(mut self) -> Self {
        self.write_failed = true;
        self
    }
}

fn is_closed_job(error: &Error) -> bool {
    matches!(
        error_kind(error),
        ErrorKind::JobClosed | ErrorKind::JobNotFound
    )
}
