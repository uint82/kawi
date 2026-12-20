use serde::de::DeserializeOwned;
use wasmtime::component::{Accessor, FutureReader, HasSelf, StreamReader};

use super::bindings::kawi::plugin::task_runner::{
    self, StartedTask, TaskEvent, TaskFinding, TaskInfo, TaskOutput, TaskSeverity, TaskState,
    TaskStatus, TaskStream,
};
use super::bindings::kawi::plugin::types::Error;
use super::convert::error_from_rpc;
use super::operation::{Batch, Operation, OperationConfig};
use super::state::{decode_json, serialize_params, WasmState};
use crate::protocol::{
    RpcError, TaskEvent as ProtocolTaskEvent, TaskFindingEvent, TaskInfo as ProtocolTaskInfo,
    TaskJobParams, TaskOutputEvent, TaskSeverity as ProtocolTaskSeverity, TaskStartParams,
    TaskStartResult, TaskState as ProtocolTaskState, TaskStatusResult,
    TaskStream as ProtocolTaskStream, PLUGIN_ERROR, PLUGIN_UNAVAILABLE,
};

impl task_runner::Host for WasmState {
    fn list_tasks(&mut self) -> Result<Vec<TaskInfo>, Error> {
        let value = self
            .bridge
            .request("task.list", serde_json::Value::Null)
            .map_err(error_from_rpc)?;
        let tasks: Vec<ProtocolTaskInfo> = decode_json(value)?;
        Ok(tasks.into_iter().map(task_info).collect())
    }

    fn status(&mut self, job: u64) -> Result<TaskStatus, Error> {
        let params = serialize_params(TaskJobParams { job })?;
        let value = self
            .bridge
            .request("task.status", params)
            .map_err(error_from_rpc)?;
        let status: TaskStatusResult = decode_json(value)?;
        Ok(task_status(status))
    }

    fn cancel(&mut self, job: u64) -> Result<(), Error> {
        let params = serialize_params(TaskJobParams { job })?;
        self.bridge
            .request("task.cancel", params)
            .map(|_| ())
            .map_err(error_from_rpc)
    }
}

type TaskStart = (
    StartedTask,
    StreamReader<TaskEvent>,
    FutureReader<Result<TaskStatus, Error>>,
);

impl task_runner::HostWithStore<WasmState> for HasSelf<WasmState> {
    async fn start(accessor: &Accessor<WasmState, Self>, name: String) -> Result<TaskStart, Error> {
        let started = accessor.with(|mut access| {
            let state = access.data_mut();
            let params = serialize_params(TaskStartParams { name })?;
            let value = state
                .bridge
                .request("task.start", params)
                .map_err(error_from_rpc)?;
            let started: TaskStartResult = decode_json(value)?;
            let operation = Operation::new(
                OperationConfig {
                    job: started.job,
                    bridge: state.bridge.clone(),
                    poll_method: "task.poll",
                    status_method: "task.status",
                    cancel_method: "task.discard",
                },
                decode_task_batch,
                decode_task_status,
                task_is_running,
            );
            Ok((started, operation))
        })?;
        let (started, operation) = started;
        accessor.with(|mut access| {
            let stream = StreamReader::new(&mut access, operation.stream()).map_err(async_error)?;
            let future = FutureReader::new(&mut access, operation.future()).map_err(async_error)?;
            Ok((
                StartedTask {
                    job: started.job,
                    name: started.name,
                },
                stream,
                future,
            ))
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

fn decode_task_batch(value: serde_json::Value) -> Result<Batch<TaskEvent>, RpcError> {
    let batch: Vec<ProtocolTaskEvent> = decode_rpc(value)?;
    let mut events = Vec::new();
    let mut exited = false;
    for event in batch {
        match event {
            ProtocolTaskEvent::Output(output) => events.push(task_output_event(output)),
            ProtocolTaskEvent::Finding(finding) => events.push(task_finding_event(finding)),
            ProtocolTaskEvent::Exited(_) => exited = true,
        }
    }
    Ok(Batch { events, exited })
}

fn decode_task_status(value: serde_json::Value) -> Result<TaskStatus, RpcError> {
    let status: TaskStatusResult = decode_rpc(value)?;
    Ok(task_status(status))
}

fn task_is_running(status: &TaskStatus) -> bool {
    matches!(status.state, TaskState::Running)
}

fn task_info(info: ProtocolTaskInfo) -> TaskInfo {
    TaskInfo {
        name: info.name,
        command: info.command,
        args: info.args,
    }
}

fn task_status(status: TaskStatusResult) -> TaskStatus {
    TaskStatus {
        job: status.job,
        name: status.name,
        state: task_state(status.state),
        exit_code: status.exit_code,
        success: status.success,
        cancelled: status.cancelled,
        duration_ms: status.duration_ms,
        findings: status.findings,
        dropped_events: status.dropped_events,
    }
}

fn task_output_event(event: TaskOutputEvent) -> TaskEvent {
    TaskEvent::Output(TaskOutput {
        job: event.job,
        channel: task_stream(event.channel),
        line: event.line,
        truncated: event.truncated,
    })
}

fn task_finding_event(event: TaskFindingEvent) -> TaskEvent {
    TaskEvent::Finding(TaskFinding {
        job: event.job,
        path: event.path,
        line: event.line,
        column: event.column,
        severity: task_severity(event.severity),
        message: event.message,
    })
}

fn task_state(state: ProtocolTaskState) -> TaskState {
    match state {
        ProtocolTaskState::Running => TaskState::Running,
        ProtocolTaskState::Exited => TaskState::Exited,
        ProtocolTaskState::Cancelled => TaskState::Cancelled,
        ProtocolTaskState::Failed => TaskState::Failed,
    }
}

fn task_stream(stream: ProtocolTaskStream) -> TaskStream {
    match stream {
        ProtocolTaskStream::Stdout => TaskStream::Stdout,
        ProtocolTaskStream::Stderr => TaskStream::Stderr,
    }
}

fn task_severity(severity: ProtocolTaskSeverity) -> TaskSeverity {
    match severity {
        ProtocolTaskSeverity::Error => TaskSeverity::Error,
        ProtocolTaskSeverity::Warning => TaskSeverity::Warning,
        ProtocolTaskSeverity::Information => TaskSeverity::Information,
        ProtocolTaskSeverity::Hint => TaskSeverity::Hint,
    }
}
