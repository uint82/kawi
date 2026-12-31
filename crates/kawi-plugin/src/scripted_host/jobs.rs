use std::collections::{BTreeMap, VecDeque};

use serde_json::Value;

use crate::protocol::{
    JobExitedEvent, JobState, ProcessJobEvent, ProcessStatusResult, RpcError, JOB_NOT_FOUND,
};

#[derive(Default)]
pub(crate) struct ScriptedJobs {
    jobs: BTreeMap<u64, ScriptedJob>,
    poll_errors: BTreeMap<u64, VecDeque<RpcError>>,
}

struct ScriptedJob {
    state: JobState,
    exit_code: Option<i32>,
    signal: Option<i32>,
    events: VecDeque<Value>,
    pending_polls: VecDeque<usize>,
}

impl ScriptedJob {
    fn running() -> Self {
        Self {
            state: JobState::Running,
            exit_code: None,
            signal: None,
            events: VecDeque::new(),
            pending_polls: VecDeque::new(),
        }
    }

    fn apply_event(&mut self, event: &Value) {
        let Ok(ProcessJobEvent::Exited(exited)) =
            serde_json::from_value::<ProcessJobEvent>(event.clone())
        else {
            return;
        };
        self.state = exited.state;
        self.exit_code = exited.exit_code;
        self.signal = exited.signal;
    }

    fn drain_events(&mut self) -> Vec<Value> {
        self.events.drain(..).collect()
    }
}

pub(crate) enum PollDecision {
    Reply(Result<Value, RpcError>),
    Hold,
}

impl ScriptedJobs {
    pub(crate) fn open(&mut self, job: u64) {
        self.jobs.entry(job).or_insert_with(ScriptedJob::running);
    }

    pub(crate) fn jobs_with_events(&self) -> Vec<u64> {
        self.jobs
            .iter()
            .filter(|(_, record)| !record.events.is_empty())
            .map(|(job, _)| *job)
            .collect()
    }

    pub(crate) fn queue_poll_error(&mut self, job: u64, error: RpcError) {
        self.poll_errors.entry(job).or_default().push_back(error);
    }

    pub(crate) fn status(&self, job: u64) -> Result<Value, RpcError> {
        let record = self.jobs.get(&job).ok_or_else(|| job_not_found(job))?;
        serialize_status(ProcessStatusResult {
            state: record.state,
            exit_code: record.exit_code,
            signal: record.signal,
        })
    }

    pub(crate) fn poll(&mut self, job: u64) -> PollDecision {
        if let Some(error) = self.take_poll_error(job) {
            return PollDecision::Reply(Err(error));
        }
        let Some(record) = self.jobs.get_mut(&job) else {
            return PollDecision::Reply(Err(job_not_found(job)));
        };
        if record.events.is_empty() {
            PollDecision::Hold
        } else {
            PollDecision::Reply(Ok(Value::Array(record.drain_events())))
        }
    }

    fn take_poll_error(&mut self, job: u64) -> Option<RpcError> {
        let queue = self.poll_errors.get_mut(&job)?;
        let error = queue.pop_front();
        if queue.is_empty() {
            self.poll_errors.remove(&job);
        }
        error
    }

    pub(crate) fn hold_poll(&mut self, job: u64, index: usize) -> bool {
        match self.jobs.get_mut(&job) {
            Some(record) => {
                record.pending_polls.push_back(index);
                true
            }
            None => false,
        }
    }

    pub(crate) fn take_pending_poll(&mut self, job: u64) -> Option<usize> {
        self.jobs.get_mut(&job)?.pending_polls.pop_front()
    }

    pub(crate) fn is_running(&self, job: u64) -> bool {
        self.jobs
            .get(&job)
            .is_some_and(|record| record.state == JobState::Running)
    }

    pub(crate) fn kill(&mut self, job: u64) -> Option<(usize, Vec<Value>)> {
        let record = self.jobs.get_mut(&job)?;
        if record.state != JobState::Running {
            return None;
        }
        record.state = JobState::Killed;
        record.exit_code = None;
        record.signal = None;
        record.events.push_back(exited_event(job, JobState::Killed));
        record
            .pending_polls
            .pop_front()
            .map(|index| (index, record.drain_events()))
    }

    pub(crate) fn cancel(&mut self, job: u64) -> Vec<usize> {
        let Some(record) = self.jobs.get_mut(&job) else {
            return Vec::new();
        };
        record.events.clear();
        record.pending_polls.drain(..).collect()
    }

    pub(crate) fn push_events(
        &mut self,
        job: u64,
        events: &[Value],
    ) -> Result<Option<(usize, Vec<Value>)>, RpcError> {
        let record = self.jobs.get_mut(&job).ok_or_else(|| job_not_found(job))?;
        for event in events {
            record.apply_event(event);
        }
        record.events.extend(events.iter().cloned());
        Ok(record
            .pending_polls
            .pop_front()
            .map(|index| (index, record.drain_events())))
    }
}

fn exited_event(job: u64, state: JobState) -> Value {
    let exited = ProcessJobEvent::Exited(JobExitedEvent {
        job,
        state,
        exit_code: None,
        signal: None,
    });
    serde_json::to_value(exited).expect("job event serializes")
}

fn serialize_status(status: ProcessStatusResult) -> Result<Value, RpcError> {
    serde_json::to_value(status)
        .map_err(|error| RpcError::new(crate::protocol::INTERNAL_ERROR, error.to_string()))
}

pub(crate) fn opened_job(method: &str, result: &Result<Value, RpcError>) -> Option<u64> {
    if !matches!(method, "process.open" | "process.open_background") {
        return None;
    }
    result.as_ref().ok()?.get("job").and_then(Value::as_u64)
}

fn job_not_found(job: u64) -> RpcError {
    RpcError::new(JOB_NOT_FOUND, format!("job not found: {job}"))
}
