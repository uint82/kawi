use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::task_runner::{self, TaskEvent, TaskState, TaskStatus, TaskStream};
use kawi_plugin_sdk::types::{Argument, Error};
use kawi_plugin_sdk::{ui_message, FutureReader, StreamReader};

const LIST: &str = "list";
const RUN: &str = "run";
const START: &str = "start";
const DRAIN: &str = "drain";
const CANCEL: &str = "cancel";
const DROP: &str = "drop";
const COUNT: &str = "count";
const CANCEL_DELAY: Duration = Duration::from_millis(50);

struct TaskHandle {
    job: u64,
    stream: StreamReader<TaskEvent>,
    future: FutureReader<Result<TaskStatus, Error>>,
}

thread_local! {
    static TASKS: RefCell<HashMap<u64, TaskHandle>> = RefCell::new(HashMap::new());
}

struct Plugin;

impl Guest for Plugin {
    async fn init(_host_protocol: u32) -> Result<(), Error> {
        Ok(())
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            LIST => list(),
            RUN => run(&args).await,
            START => start(&args).await,
            DRAIN => drain(&args).await,
            CANCEL => cancel(&args).await,
            DROP => drop_stream(&args).await,
            COUNT => count(&args).await,
            _ => message("unknown command"),
        }
    }

    async fn on_event(_event: kawi_plugin_sdk::types::Event) {}
}

fn list() -> Result<Argument, Error> {
    let names = task_runner::list_tasks()?
        .into_iter()
        .map(|task| task.name)
        .collect::<Vec<_>>();
    message(&names.join(","))
}

async fn run(args: &[Argument]) -> Result<Argument, Error> {
    let handle = match open_task(args).await {
        Ok(handle) => handle,
        Err(error) => return message(&error_text(&error)),
    };
    let job = handle.job;
    let (status, events) = finish(handle).await?;
    message(&format!("{job}|{}|{}", format_status(&status), events))
}

async fn start(args: &[Argument]) -> Result<Argument, Error> {
    match open_task(args).await {
        Ok(handle) => {
            let job = handle.job;
            store(handle);
            message(&job.to_string())
        }
        Err(error) => message(&error_text(&error)),
    }
}

async fn drain(args: &[Argument]) -> Result<Argument, Error> {
    let job = parse_job(args)?;
    let Some(handle) = TASKS.with(|tasks| tasks.borrow_mut().remove(&job)) else {
        return Err(error("task is not open"));
    };
    let (status, events) = finish(handle).await?;
    message(&format!("{}{}", format_status(&status), events))
}

async fn cancel(args: &[Argument]) -> Result<Argument, Error> {
    let handle = match open_task(args).await {
        Ok(handle) => handle,
        Err(error) => return message(&error_text(&error)),
    };
    std::thread::sleep(CANCEL_DELAY);
    task_runner::cancel(handle.job)?;
    let status = handle.future.await?;
    message(&format_status(&status))
}

async fn drop_stream(args: &[Argument]) -> Result<Argument, Error> {
    let handle = open_task(args).await?;
    drop(handle.stream);
    let status = handle.future.await?;
    message(&format_status(&status))
}

async fn count(args: &[Argument]) -> Result<Argument, Error> {
    let name = parse_name(args)?;
    let (_started, mut stream, future) = task_runner::start(name.to_string()).await?;
    let mut count = 0;
    while let Some(_event) = stream.next().await {
        count += 1;
    }
    let status = future.await?;
    message(&format!("count:{count}:{}", format_status(&status)))
}

async fn open_task(args: &[Argument]) -> Result<TaskHandle, Error> {
    let name = parse_name(args)?;
    let (started, stream, future) = task_runner::start(name.to_string()).await?;
    Ok(TaskHandle {
        job: started.job,
        stream,
        future,
    })
}

fn store(handle: TaskHandle) {
    TASKS.with(|tasks| {
        tasks.borrow_mut().insert(handle.job, handle);
    });
}

async fn finish(handle: TaskHandle) -> Result<(TaskStatus, String), Error> {
    let mut handle = handle;
    let mut text = String::new();
    while let Some(event) = handle.stream.next().await {
        match event {
            TaskEvent::Output(output) => {
                let channel = match output.channel {
                    TaskStream::Stdout => "out",
                    TaskStream::Stderr => "err",
                };
                text.push_str(&format!("|{channel}={}", output.line));
            }
            TaskEvent::Finding(finding) => {
                text.push_str(&format!(
                    "|find={}:{}:{}:{}",
                    finding.line,
                    finding.column,
                    severity_name(finding.severity),
                    finding.message
                ));
            }
        }
    }
    let status = handle.future.await?;
    text.push_str(&format!(
        "|end={}{}{}",
        state_name(status.state),
        status.exit_code.unwrap_or(0),
        if status.success { "T" } else { "F" }
    ));
    Ok((status, text))
}

fn format_status(status: &TaskStatus) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        state_name(status.state),
        status
            .exit_code
            .map_or_else(|| "-".to_string(), |code| code.to_string()),
        if status.success { "T" } else { "F" },
        if status.cancelled { "T" } else { "F" },
        status.findings,
        status.dropped_events,
        if status.duration_ms > 0 { "T" } else { "F" }
    )
}

fn state_name(state: TaskState) -> &'static str {
    match state {
        TaskState::Running => "R",
        TaskState::Exited => "E",
        TaskState::Cancelled => "C",
        TaskState::Failed => "F",
    }
}

fn severity_name(severity: kawi_plugin_sdk::task_runner::TaskSeverity) -> &'static str {
    use kawi_plugin_sdk::task_runner::TaskSeverity;
    match severity {
        TaskSeverity::Error => "E",
        TaskSeverity::Warning => "W",
        TaskSeverity::Information => "I",
        TaskSeverity::Hint => "H",
    }
}

fn parse_name(args: &[Argument]) -> Result<&str, Error> {
    match args.first() {
        Some(Argument::Text(value)) => Ok(value),
        _ => Err(error("missing task name")),
    }
}

fn parse_job(args: &[Argument]) -> Result<u64, Error> {
    match args.first() {
        Some(Argument::Text(value)) => value.parse().map_err(|_| error("invalid job")),
        _ => Err(error("missing job")),
    }
}

fn error_text(error: &Error) -> String {
    format!("err={}:{}", error.code, error.message)
}

fn message(text: &str) -> Result<Argument, Error> {
    ui_message::message(text)?;
    Ok(Argument::Null)
}

fn error(message: &str) -> Error {
    Error {
        code: kawi_plugin_sdk::INVALID_PARAMS,
        message: message.to_string(),
        capability: None,
    }
}

kawi_plugin_sdk::export!(Plugin);

impl CallbackGuest for Plugin {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}
