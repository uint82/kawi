//! One active listing job.
//!
//! The job owns both host reads: output events and the terminal result future.
//! Dropping the output stream requests cancellation; `stop` forces termination
//! and tolerates an already closed job so cleanup stays idempotent.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use kawi_plugin_sdk::process_jobs::{self, JobEvent, JobOutput, JobState, JobStatus, JobStream};
use kawi_plugin_sdk::types::Error;
use kawi_plugin_sdk::{error_kind, ErrorKind, FutureReader, StreamReader};

use crate::adapter::AdapterOutcome;

type ReadFuture = Pin<Box<dyn Future<Output = (StreamReader<JobEvent>, Option<JobEvent>)>>>;
type TerminalFuture = Pin<Box<dyn Future<Output = Result<JobStatus, Error>>>>;

pub enum JobPoll {
    Pending,
    Output(JobOutput),
    StreamEnded,
    Progress,
    Finished,
}

enum ReadPoll {
    Pending,
    Output(JobOutput),
    StreamEnded,
}

enum TerminalPoll {
    Pending,
    Progress,
    Finished,
}

pub struct ActiveJob {
    id: u64,
    read: Option<ReadFuture>,
    terminal: Option<TerminalFuture>,
    terminal_result: Option<Result<JobStatus, Error>>,
    stream_ended: bool,
    stopped: bool,
}

impl ActiveJob {
    pub fn new(
        id: u64,
        stream: StreamReader<JobEvent>,
        future: FutureReader<Result<JobStatus, Error>>,
    ) -> Self {
        Self {
            id,
            read: Some(read_next(stream)),
            terminal: Some(Box::pin(async move { future.await })),
            terminal_result: None,
            stream_ended: false,
            stopped: false,
        }
    }

    pub fn poll(&mut self, cx: &mut Context<'_>) -> JobPoll {
        match self.poll_read(cx) {
            ReadPoll::Pending => {}
            ReadPoll::Output(output) => return JobPoll::Output(output),
            ReadPoll::StreamEnded => return JobPoll::StreamEnded,
        }
        match self.poll_terminal(cx) {
            TerminalPoll::Pending => JobPoll::Pending,
            TerminalPoll::Progress => JobPoll::Progress,
            TerminalPoll::Finished => self.finished(),
        }
    }

    pub fn stop(&mut self) -> Result<(), Error> {
        if self.stopped {
            return Ok(());
        }
        self.stopped = true;
        let result = process_jobs::kill(self.id);
        self.read = None;
        self.terminal = None;
        result.or_else(ignore_closed_job)
    }

    pub fn outcome(&self) -> AdapterOutcome {
        match self.terminal_result.as_ref() {
            Some(Ok(status)) => status_outcome(status),
            _ => AdapterOutcome::IntermediateFailure,
        }
    }

    pub fn terminal_error(&self) -> Option<&Error> {
        match self.terminal_result.as_ref() {
            Some(Err(error)) => Some(error),
            _ => None,
        }
    }

    pub fn exit_code(&self) -> Option<i32> {
        match self.terminal_result.as_ref() {
            Some(Ok(status)) if status.state == JobState::Exited => status.exit_code,
            _ => None,
        }
    }

    fn poll_read(&mut self, cx: &mut Context<'_>) -> ReadPoll {
        let ready = match self.read.as_mut() {
            Some(read) => match read.as_mut().poll(cx) {
                Poll::Ready(result) => Some(result),
                Poll::Pending => None,
            },
            None => None,
        };
        let Some((stream, event)) = ready else {
            return ReadPoll::Pending;
        };
        self.read = None;
        match event {
            Some(JobEvent::Output(output)) => {
                self.read = Some(read_next(stream));
                ReadPoll::Output(output)
            }
            None => {
                drop(stream);
                self.stream_ended = true;
                ReadPoll::StreamEnded
            }
        }
    }

    fn poll_terminal(&mut self, cx: &mut Context<'_>) -> TerminalPoll {
        let ready = match self.terminal.as_mut() {
            Some(terminal) => match terminal.as_mut().poll(cx) {
                Poll::Ready(result) => Some(result),
                Poll::Pending => None,
            },
            None => None,
        };
        if let Some(result) = ready {
            self.terminal = None;
            self.terminal_result = Some(result);
            return if self.stream_ended {
                TerminalPoll::Finished
            } else {
                TerminalPoll::Progress
            };
        }
        if self.stream_ended && self.terminal_result.is_some() {
            TerminalPoll::Finished
        } else {
            TerminalPoll::Pending
        }
    }

    fn finished(&mut self) -> JobPoll {
        self.stopped = true;
        JobPoll::Finished
    }
}

impl Drop for ActiveJob {
    fn drop(&mut self) {
        // Session exits already call stop explicitly; this covers unwind paths.
        let _ = self.stop();
    }
}

fn ignore_closed_job(error: Error) -> Result<(), Error> {
    match error_kind(&error) {
        ErrorKind::JobClosed | ErrorKind::JobNotFound => Ok(()),
        _ => Err(error),
    }
}

fn status_outcome(status: &JobStatus) -> AdapterOutcome {
    match status.state {
        JobState::Exited if status.exit_code == Some(0) => AdapterOutcome::Exited { success: true },
        JobState::Exited => AdapterOutcome::Exited { success: false },
        JobState::Killed => AdapterOutcome::Cancelled,
        JobState::Failed | JobState::Running => AdapterOutcome::IntermediateFailure,
    }
}

fn read_next(mut stream: StreamReader<JobEvent>) -> ReadFuture {
    Box::pin(async move {
        let event = stream.next().await;
        (stream, event)
    })
}

pub fn is_stdout(output: &JobOutput) -> bool {
    matches!(output.channel, JobStream::Stdout)
}

#[cfg(test)]
mod tests {
    use kawi_plugin_sdk::process_jobs::{JobOutput, JobState, JobStatus, JobStream};
    use kawi_plugin_sdk::types::Error;
    use kawi_plugin_sdk::{INVALID_PARAMS, JOB_CLOSED, JOB_NOT_FOUND};

    use super::{ignore_closed_job, is_stdout, status_outcome};
    use crate::adapter::AdapterOutcome;

    fn status(state: JobState, exit_code: Option<i32>) -> JobStatus {
        JobStatus {
            state,
            exit_code,
            signal: None,
        }
    }

    #[test]
    fn successful_exit_requires_a_zero_exit_code() {
        assert_eq!(
            status_outcome(&status(JobState::Exited, Some(0))),
            AdapterOutcome::Exited { success: true }
        );
        assert_eq!(
            status_outcome(&status(JobState::Exited, Some(1))),
            AdapterOutcome::Exited { success: false }
        );
        assert_eq!(
            status_outcome(&status(JobState::Exited, None)),
            AdapterOutcome::Exited { success: false }
        );
    }

    #[test]
    fn non_exited_states_map_to_cancelled_or_intermediate() {
        assert_eq!(
            status_outcome(&status(JobState::Killed, None)),
            AdapterOutcome::Cancelled
        );
        assert_eq!(
            status_outcome(&status(JobState::Failed, None)),
            AdapterOutcome::IntermediateFailure
        );
        assert_eq!(
            status_outcome(&status(JobState::Running, None)),
            AdapterOutcome::IntermediateFailure
        );
    }

    #[test]
    fn stdout_channel_is_distinguished_from_stderr() {
        let mut output = JobOutput {
            job: 9,
            channel: JobStream::Stdout,
            data: String::new(),
            truncated: false,
        };
        assert!(is_stdout(&output));
        output.channel = JobStream::Stderr;
        assert!(!is_stdout(&output));
    }

    #[test]
    fn already_closed_job_kill_errors_are_ignored() {
        for code in [JOB_CLOSED, JOB_NOT_FOUND] {
            let error = Error {
                code,
                message: String::new(),
                capability: None,
            };
            assert!(ignore_closed_job(error).is_ok());
        }
        let error = Error {
            code: INVALID_PARAMS,
            message: String::new(),
            capability: None,
        };
        assert!(ignore_closed_job(error).is_err());
    }
}
