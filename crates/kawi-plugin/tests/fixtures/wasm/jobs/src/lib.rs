use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, Guest as CallbackGuest, ProcessJob,
};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::process_jobs::{
    self, JobEvent, JobSignal, JobStatus, JobStream, OpenParams, StdinMode,
};
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::{ui_message, FutureReader, StreamReader, INVALID_PARAMS};

const START: &str = "start";
const ECHO: &str = "echo";
const SIGNAL: &str = "signal";
const KILL: &str = "kill";
const DRAIN: &str = "drain";
const DROP: &str = "drop";
const COUNT: &str = "count";
const WAIT: &str = "wait";
const BACKGROUND: &str = "background";
const BACKGROUND_KILL: &str = "background-kill";

struct JobHandle {
    id: u64,
    stream: StreamReader<JobEvent>,
    future: FutureReader<Result<JobStatus, Error>>,
}

thread_local! {
    static JOBS: RefCell<HashMap<u64, JobHandle>> = RefCell::new(HashMap::new());
    static KILL_JOBS: RefCell<BTreeSet<u64>> = const { RefCell::new(BTreeSet::new()) };
    static BACKGROUND_OUTPUT: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
}

struct Plugin;

impl Guest for Plugin {
    async fn init(_host_protocol: u32) -> Result<(), Error> {
        Ok(())
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            START => start().await,
            ECHO => echo().await,
            SIGNAL => signal().await,
            KILL => kill().await,
            DRAIN => drain(&args).await,
            DROP => drop_stream().await,
            COUNT => count().await,
            WAIT => wait().await,
            BACKGROUND => background().await,
            BACKGROUND_KILL => background_kill().await,
            _ => Err(error("unknown command")),
        }
    }

    async fn on_event(_event: Event) {}
}

async fn start() -> Result<Argument, Error> {
    open_and_report(OpenParams {
        command: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            "printf hello; printf err >&2; exit 7".to_string(),
        ],
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Null,
    })
    .await
}

async fn echo() -> Result<Argument, Error> {
    let (id, stream, future) = process_jobs::open(OpenParams {
        command: "/bin/cat".to_string(),
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Pipe,
    })
    .await?;
    store(JobHandle { id, stream, future });
    process_jobs::write(id, "hello\n")?;
    process_jobs::close_stdin(id)?;
    message(&id.to_string())?;
    Ok(Argument::Null)
}

async fn signal() -> Result<Argument, Error> {
    let (id, stream, future) = open_sleep().await?;
    process_jobs::signal(id, JobSignal::Terminate)?;
    message(&id.to_string())?;
    store(JobHandle { id, stream, future });
    Ok(Argument::Null)
}

async fn kill() -> Result<Argument, Error> {
    let (id, stream, future) = open_sleep().await?;
    process_jobs::kill(id)?;
    message(&id.to_string())?;
    store(JobHandle { id, stream, future });
    Ok(Argument::Null)
}

async fn drop_stream() -> Result<Argument, Error> {
    let (_id, stream, future) = open_sleep().await?;
    drop(stream);
    let status = future.await?;
    message(&format!(
        "drop:{:?}:{:?}:{:?};",
        status.state, status.exit_code, status.signal
    ))?;
    Ok(Argument::Null)
}

async fn count() -> Result<Argument, Error> {
    let (_id, mut stream, future) = process_jobs::open(OpenParams {
        command: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            "i=0; while [ $i -lt 1500 ]; do printf 'line%s\\n' \"$i\"; i=$((i+1)); done"
                .to_string(),
        ],
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Null,
    })
    .await?;
    let mut lines = 0;
    while let Some(JobEvent::Output(output)) = stream.next().await {
        lines += output.data.matches('\n').count();
    }
    let status = future.await?;
    message(&format!("count:{lines}:{:?};", status.state))?;
    Ok(Argument::Null)
}

async fn wait() -> Result<Argument, Error> {
    let (_id, mut stream, future) = open_sleep().await?;
    message("opened")?;
    while let Some(_event) = stream.next().await {}
    let status = future.await?;
    message(&format!("{:?}", status.state))?;
    Ok(Argument::Null)
}

async fn background() -> Result<Argument, Error> {
    let id = process_jobs::open_background(&OpenParams {
        command: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            "printf bg; printf err >&2; exit 4".to_string(),
        ],
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Null,
    })?;
    message(&id.to_string())?;
    Ok(Argument::Null)
}

async fn background_kill() -> Result<Argument, Error> {
    let id = process_jobs::open_background(&OpenParams {
        command: "/bin/sh".to_string(),
        args: vec!["-c".to_string(), "printf started; sleep 5".to_string()],
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Null,
    })?;
    KILL_JOBS.with(|jobs| jobs.borrow_mut().insert(id));
    message(&id.to_string())?;
    Ok(Argument::Null)
}

async fn open_sleep() -> Result<
    (
        u64,
        StreamReader<JobEvent>,
        FutureReader<Result<JobStatus, Error>>,
    ),
    Error,
> {
    process_jobs::open(OpenParams {
        command: "/bin/sleep".to_string(),
        args: vec!["5".to_string()],
        cwd: None,
        env: Vec::new(),
        stdin: StdinMode::Null,
    })
    .await
}

async fn open_and_report(params: OpenParams) -> Result<Argument, Error> {
    let (id, stream, future) = process_jobs::open(params).await?;
    message(&id.to_string())?;
    store(JobHandle { id, stream, future });
    Ok(Argument::Null)
}

fn store(job: JobHandle) {
    JOBS.with(|jobs| {
        jobs.borrow_mut().insert(job.id, job);
    });
}

async fn drain(args: &[Argument]) -> Result<Argument, Error> {
    let job = parse_job(args)?;
    let Some(mut handle) = JOBS.with(|jobs| jobs.borrow_mut().remove(&job)) else {
        return Err(error("job is not open"));
    };
    let mut text = String::new();
    while let Some(JobEvent::Output(output)) = handle.stream.next().await {
        text.push_str(channel_name(output.channel));
        text.push(':');
        text.push_str(&output.data);
        text.push(';');
    }
    let status = handle.future.await?;
    text.push_str(&format!(
        "exit:{:?}:{:?}:{:?};",
        status.state, status.exit_code, status.signal
    ));
    message(&text)?;
    Ok(Argument::Null)
}

fn parse_job(args: &[Argument]) -> Result<u64, Error> {
    match args.first() {
        Some(Argument::Text(value)) => value.parse().map_err(|_| error("invalid job")),
        _ => Err(error("missing job")),
    }
}

fn channel_name(channel: JobStream) -> &'static str {
    match channel {
        JobStream::Stdout => "out",
        JobStream::Stderr => "err",
    }
}

fn message(text: &str) -> Result<(), Error> {
    ui_message::message(text)
}

fn error(message: &str) -> Error {
    Error {
        code: INVALID_PARAMS,
        message: message.to_string(),
        capability: None,
    }
}

kawi_plugin_sdk::export!(Plugin);

impl CallbackGuest for Plugin {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        let Callback::ProcessJob(ProcessJob { job }) = callback else {
            return Ok(());
        };
        if KILL_JOBS.with(|jobs| jobs.borrow_mut().remove(&job)) {
            process_jobs::kill(job)?;
            return Ok(());
        }
        let drained = process_jobs::drain(job)?;
        let mut text = BACKGROUND_OUTPUT
            .with(|outputs| outputs.borrow_mut().remove(&job))
            .unwrap_or_else(|| format!("bg:{job}:"));
        for output in drained.output {
            text.push_str(channel_name(output.channel));
            text.push(':');
            text.push_str(&output.data);
            text.push(';');
        }
        if let Some(status) = drained.status {
            text.push_str(&format!(
                "exit:{:?}:{:?}:{:?};",
                status.state, status.exit_code, status.signal
            ));
            message(&text)?;
        } else {
            BACKGROUND_OUTPUT.with(|outputs| outputs.borrow_mut().insert(job, text));
        }
        Ok(())
    }
}
