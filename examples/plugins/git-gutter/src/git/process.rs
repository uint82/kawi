use kawi_plugin_sdk::process_jobs::{self, JobState, JobStream};
use kawi_plugin_sdk::types::Error;

use super::command::CommandSpec;
use crate::errors::{is_closed_job, is_denied};
use crate::limits::MAX_PATH_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartFailure {
    Denied,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    Pending,
    Done(String),
    Denied,
    Failed,
}

pub struct ActiveJob {
    id: u64,
    limit: usize,
    stdout: String,
}

impl ActiveJob {
    pub fn start(workspace: &str, spec: &CommandSpec) -> Result<Self, StartFailure> {
        if !spec.is_well_formed() || workspace.len() > MAX_PATH_BYTES {
            return Err(StartFailure::Failed);
        }
        let id =
            process_jobs::open_background(&spec.to_open_params(workspace)).map_err(|error| {
                if is_denied(&error) {
                    StartFailure::Denied
                } else {
                    StartFailure::Failed
                }
            })?;
        Ok(Self {
            id,
            limit: spec.stdout_limit,
            stdout: String::new(),
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn poll(&mut self) -> Poll {
        let drained = match process_jobs::drain(self.id) {
            Ok(drained) => drained,
            Err(error) if is_denied(&error) => return Poll::Denied,
            Err(_) => return Poll::Failed,
        };
        for output in drained.output {
            if !matches!(output.channel, JobStream::Stdout) {
                continue;
            }
            let exceeds = output.truncated
                || self
                    .stdout
                    .len()
                    .checked_add(output.data.len())
                    .is_none_or(|size| size > self.limit);
            if exceeds {
                let _ = kill_ignoring_closed(self.id);
                return Poll::Failed;
            }
            self.stdout.push_str(&output.data);
        }
        let Some(status) = drained.status else {
            return Poll::Pending;
        };
        let success = matches!(status.state, JobState::Exited) && status.exit_code == Some(0);
        if success {
            Poll::Done(std::mem::take(&mut self.stdout))
        } else {
            Poll::Failed
        }
    }

    pub fn kill(self) {
        let _ = kill_ignoring_closed(self.id);
    }
}

fn kill_ignoring_closed(id: u64) -> Result<(), Error> {
    process_jobs::kill(id).or_else(|error| {
        if is_closed_job(&error) {
            Ok(())
        } else {
            Err(error)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::StartFailure;

    #[test]
    fn malformed_specs_fail_before_spawning() {
        let spec = crate::git::command::CommandSpec {
            args: vec!["x".repeat(crate::limits::MAX_ARGUMENT_BYTES + 1)],
            stdout_limit: 10,
        };
        let result = super::ActiveJob::start("$WORKSPACE", &spec);
        assert!(matches!(result, Err(StartFailure::Failed)));
    }
}
