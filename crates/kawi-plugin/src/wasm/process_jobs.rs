use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use wasmtime::component::{Accessor, FutureReader, HasSelf, StreamReader};

use super::bindings::kawi::plugin::process_jobs::{
    self, JobDrain, JobEvent, JobOutput, JobSignal, JobState, JobStatus, JobStream, OpenParams,
    StdinMode,
};
use super::bindings::kawi::plugin::types::Error;
use super::convert::error_from_rpc;
use super::operation::{Batch, Operation, OperationConfig};
use super::state::{decode_json, serialize_params, WasmState};
use crate::protocol::{
    JobOutputEvent, JobState as ProtocolJobState, JobStream as ProtocolJobStream, ProcessJobEvent,
    ProcessJobParams, ProcessOpenParams, ProcessOpenResult, ProcessSignal, ProcessSignalParams,
    ProcessStatusResult, ProcessWriteParams, RpcError, StdinMode as ProtocolStdinMode,
    PLUGIN_ERROR, PLUGIN_UNAVAILABLE,
};

impl process_jobs::Host for WasmState {
    fn open_background(&mut self, params: OpenParams) -> Result<u64, Error> {
        let params = open_params(params)?;
        let value = self
            .bridge
            .request("process.open_background", serialize_params(params)?)
            .map_err(error_from_rpc)?;
        let result: ProcessOpenResult = decode_json(value)?;
        Ok(result.job)
    }

    fn drain(&mut self, job: u64) -> Result<JobDrain, Error> {
        let params = ProcessJobParams { job };
        let value = self
            .bridge
            .request("process.poll", serialize_params(params)?)
            .map_err(error_from_rpc)?;
        let events: Vec<ProcessJobEvent> = decode_json(value)?;
        let mut output = Vec::new();
        let mut status = None;
        for event in events {
            match event {
                ProcessJobEvent::Output(event) => output.push(JobOutput {
                    job: event.job,
                    channel: job_stream(event.stream),
                    data: event.data,
                    truncated: event.truncated,
                }),
                ProcessJobEvent::Exited(event) => {
                    status = Some(job_status(ProcessStatusResult {
                        state: event.state,
                        exit_code: event.exit_code,
                        signal: event.signal,
                    }));
                }
            }
        }
        Ok(JobDrain { output, status })
    }

    fn write(&mut self, job: u64, data: String) -> Result<(), Error> {
        let params = ProcessWriteParams { job, data };
        self.bridge
            .request("process.write", serialize_params(params)?)
            .map(|_| ())
            .map_err(error_from_rpc)
    }

    fn close_stdin(&mut self, job: u64) -> Result<(), Error> {
        let params = ProcessJobParams { job };
        self.bridge
            .request("process.close_stdin", serialize_params(params)?)
            .map(|_| ())
            .map_err(error_from_rpc)
    }

    fn signal(&mut self, job: u64, signal: JobSignal) -> Result<(), Error> {
        let params = ProcessSignalParams {
            job,
            signal: process_signal(signal),
        };
        self.bridge
            .request("process.signal", serialize_params(params)?)
            .map(|_| ())
            .map_err(error_from_rpc)
    }

    fn kill(&mut self, job: u64) -> Result<(), Error> {
        let params = ProcessJobParams { job };
        self.bridge
            .request("process.kill", serialize_params(params)?)
            .map(|_| ())
            .map_err(error_from_rpc)
    }

    fn status(&mut self, job: u64) -> Result<JobStatus, Error> {
        let params = ProcessJobParams { job };
        let value = self
            .bridge
            .request("process.status", serialize_params(params)?)
            .map_err(error_from_rpc)?;
        let status: ProcessStatusResult = decode_json(value)?;
        Ok(job_status(status))
    }
}

type JobOpen = (
    u64,
    StreamReader<JobEvent>,
    FutureReader<Result<JobStatus, Error>>,
);

impl process_jobs::HostWithStore<WasmState> for HasSelf<WasmState> {
    async fn open(
        accessor: &Accessor<WasmState, Self>,
        params: OpenParams,
    ) -> Result<JobOpen, Error> {
        let opened = accessor.with(|mut access| {
            let state = access.data_mut();
            let params = open_params(params)?;
            let value = state
                .bridge
                .request("process.open", serialize_params(params)?)
                .map_err(error_from_rpc)?;
            let result: ProcessOpenResult = decode_json(value)?;
            let operation = Operation::new(
                OperationConfig {
                    job: result.job,
                    bridge: state.bridge.clone(),
                    poll_method: "process.poll",
                    status_method: "process.status",
                    cancel_method: "process.cancel",
                },
                decode_job_batch,
                decode_job_status,
                job_is_running,
            );
            Ok((result.job, operation))
        })?;
        let (job, operation) = opened;
        accessor.with(|mut access| {
            let stream = StreamReader::new(&mut access, operation.stream()).map_err(async_error)?;
            let future = FutureReader::new(&mut access, operation.future()).map_err(async_error)?;
            Ok((job, stream, future))
        })
    }
}

fn async_error(error: wasmtime::Error) -> Error {
    error_from_rpc(RpcError::new(
        PLUGIN_ERROR,
        format!("async handle: {error:#}"),
    ))
}

fn decode_rpc<T: DeserializeOwned>(value: serde_json::Value) -> Result<T, RpcError> {
    serde_json::from_value(value)
        .map_err(|error| RpcError::new(PLUGIN_UNAVAILABLE, error.to_string()))
}

fn decode_job_batch(value: serde_json::Value) -> Result<Batch<JobEvent>, RpcError> {
    let batch: Vec<ProcessJobEvent> = decode_rpc(value)?;
    let mut events = Vec::new();
    let mut exited = false;
    for event in batch {
        match event {
            ProcessJobEvent::Output(output) => events.push(job_output(output)),
            ProcessJobEvent::Exited(_) => exited = true,
        }
    }
    Ok(Batch { events, exited })
}

fn decode_job_status(value: serde_json::Value) -> Result<JobStatus, RpcError> {
    let status: ProcessStatusResult = decode_rpc(value)?;
    Ok(job_status(status))
}

fn job_is_running(status: &JobStatus) -> bool {
    matches!(status.state, JobState::Running)
}

fn open_params(params: OpenParams) -> Result<ProcessOpenParams, Error> {
    let mut env = BTreeMap::new();
    for (key, value) in params.env {
        if env.insert(key.clone(), value).is_some() {
            return Err(error_from_rpc(RpcError::invalid_params(format!(
                "duplicate environment key: {key}"
            ))));
        }
    }
    Ok(ProcessOpenParams {
        command: params.command,
        args: params.args,
        cwd: params.cwd,
        env,
        stdin: stdin_mode(params.stdin),
    })
}

fn stdin_mode(mode: StdinMode) -> ProtocolStdinMode {
    match mode {
        StdinMode::Pipe => ProtocolStdinMode::Pipe,
        StdinMode::Null => ProtocolStdinMode::Null,
    }
}

fn process_signal(signal: JobSignal) -> ProcessSignal {
    match signal {
        JobSignal::Interrupt => ProcessSignal::Interrupt,
        JobSignal::Terminate => ProcessSignal::Terminate,
        JobSignal::Kill => ProcessSignal::Kill,
    }
}

fn job_status(status: ProcessStatusResult) -> JobStatus {
    JobStatus {
        state: job_state(status.state),
        exit_code: status.exit_code,
        signal: status.signal,
    }
}

fn job_output(event: JobOutputEvent) -> JobEvent {
    JobEvent::Output(JobOutput {
        job: event.job,
        channel: job_stream(event.stream),
        data: event.data,
        truncated: event.truncated,
    })
}

fn job_state(state: ProtocolJobState) -> JobState {
    match state {
        ProtocolJobState::Running => JobState::Running,
        ProtocolJobState::Exited => JobState::Exited,
        ProtocolJobState::Killed => JobState::Killed,
        ProtocolJobState::Failed => JobState::Failed,
    }
}

fn job_stream(stream: ProtocolJobStream) -> JobStream {
    match stream {
        ProtocolJobStream::Stdout => JobStream::Stdout,
        ProtocolJobStream::Stderr => JobStream::Stderr,
    }
}
