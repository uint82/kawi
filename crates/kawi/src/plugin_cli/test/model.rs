use std::collections::{BTreeMap, VecDeque};

use kawi_plugin::{Capability, NotifyOutcome, ProcessJobEvent};
use serde_json::{Map, Value};

pub struct Case {
    pub name: String,
    pub revoke: Vec<Capability>,
    pub replies: BTreeMap<String, VecDeque<ScriptedReply>>,
    pub steps: Vec<Step>,
}

pub struct ScriptedReply {
    pub hold: Option<String>,
    pub outcome: ReplyOutcome,
}

pub enum ReplyOutcome {
    Ok(Value),
    Error(ErrorSpec),
}

pub struct ErrorSpec {
    pub code: i64,
    pub label: String,
    pub message: Option<String>,
    pub default_message: String,
    pub data: Option<Value>,
}

pub struct Step {
    pub action: Action,
    pub requests: Option<RequestAssertion>,
}

pub enum Action {
    Start {
        command: String,
        handle: String,
        args: Value,
    },
    Finish {
        handle: String,
        expect: ResultExpect,
    },
    Invoke {
        command: String,
        args: Value,
        expect: ResultExpect,
    },
    Release(String),
    Job {
        job: u64,
        event: ProcessJobEvent,
    },
    Event {
        event: String,
        payload: Value,
        expect: NotifyOutcome,
    },
    Callback {
        callback: Callback,
        expect: NotifyOutcome,
    },
}

impl Action {
    #[cfg(feature = "wasm")]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Start { .. } => "start",
            Self::Finish { .. } => "finish",
            Self::Invoke { .. } => "invoke",
            Self::Release(_) => "release",
            Self::Job { .. } => "job",
            Self::Event { .. } => "event",
            Self::Callback { .. } => "callback",
        }
    }
}

pub enum Callback {
    Autocmd {
        registration: u64,
        event: String,
        payload: Value,
    },
    Timer {
        timer: u64,
        payload: Option<String>,
    },
    ProcessJob {
        job: u64,
    },
}

pub enum ResultExpect {
    Ok(Value),
    Error(ErrorSpec),
}

pub enum RequestAssertion {
    Ordered(Vec<RequestPattern>),
    Unordered(Vec<RequestPattern>),
}

pub struct RequestPattern {
    pub method: String,
    pub params: Option<Map<String, Value>>,
    pub denied: Option<bool>,
}
