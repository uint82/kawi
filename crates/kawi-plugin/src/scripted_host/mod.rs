use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use serde_json::Value;

use crate::capability::{
    advertised_host_methods, Capability, CapabilityRegistry, CapabilityRequests,
    EffectiveCapabilities,
};
use crate::error::PluginError;
use crate::host::{PluginHost, PluginStatus};
use crate::manifest::PluginWarning;
use crate::protocol::{InvocationContext, RpcError};
use crate::NotifyOutcome;

mod driver;
mod jobs;
mod setup;
mod state;

pub use driver::{HostResponder, ScriptReply};
pub use setup::ScriptedHostBuilder;
use state::{complete_pending, CoreShared, PendingCompletion};

pub use state::{HostObservation, HostRequestRecord};

#[derive(Debug)]
pub enum ScriptedHostError {
    Io(std::io::Error),
    NoPlugin,
    MultiplePlugins(usize),
    Plugin(PluginError),
    TimedOut,
}

impl fmt::Display for ScriptedHostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::NoPlugin => write!(formatter, "no plugin found in directory"),
            Self::MultiplePlugins(count) => {
                write!(formatter, "expected one plugin, found {count}")
            }
            Self::Plugin(error) => write!(formatter, "{error}"),
            Self::TimedOut => write!(formatter, "invocation timed out"),
        }
    }
}

impl std::error::Error for ScriptedHostError {}

impl From<std::io::Error> for ScriptedHostError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<PluginError> for ScriptedHostError {
    fn from(error: PluginError) -> Self {
        Self::Plugin(error)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettleOutcome {
    Waiting,
    Finished(Result<Value, PluginError>),
    TimedOut,
}

pub struct ScriptedHost {
    plugin: String,
    root: PathBuf,
    workspace: PathBuf,
    config: PathBuf,
    home: PathBuf,
    plugin_data: PathBuf,
    warnings: Vec<PluginWarning>,
    declared: CapabilityRequests,
    host: Arc<PluginHost>,
    registry: CapabilityRegistry,
    shared: Arc<CoreShared>,
    stop: Arc<AtomicBool>,
    driver: Option<JoinHandle<()>>,
    _wake: mpsc::Receiver<()>,
}

impl ScriptedHost {
    pub fn builder(plugin_dir: impl Into<PathBuf>) -> ScriptedHostBuilder {
        ScriptedHostBuilder::new(plugin_dir.into())
    }

    pub fn plugin_name(&self) -> &str {
        &self.plugin
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn plugin_data(&self) -> &Path {
        &self.plugin_data
    }

    pub fn warnings(&self) -> &[PluginWarning] {
        &self.warnings
    }

    pub fn status(&self) -> Option<PluginStatus> {
        self.host.status(&self.plugin)
    }

    pub fn activate(&self) -> Result<(), PluginError> {
        self.host.activate(&self.plugin)
    }

    pub fn restart(&self) -> Result<(), PluginError> {
        self.host.restart(&self.plugin)
    }

    pub fn notify(&self, event: &str, payload: Value) -> Result<NotifyOutcome, PluginError> {
        self.host.notify(&self.plugin, event, payload)
    }

    pub fn start_invocation(
        &self,
        command: &str,
        args: Value,
        context: InvocationContext,
    ) -> Result<u64, PluginError> {
        self.host.invoke(&self.plugin, command, args, context)
    }

    pub fn observation(&self) -> HostObservation {
        self.shared.observation()
    }

    pub fn advertised_host_methods(&self) -> Vec<&'static str> {
        advertised_host_methods(&self.registry, &self.plugin)
    }

    pub fn set_grants(&self, capabilities: &[Capability]) {
        let granted = self
            .declared
            .iter()
            .filter(|(capability, _)| capabilities.contains(capability))
            .map(|(capability, scope)| (capability, scope.clone()))
            .collect();
        self.replace_grants(EffectiveCapabilities { granted });
    }

    pub fn replace_grants(&self, grants: EffectiveCapabilities) {
        self.registry
            .replace(BTreeMap::from([(self.plugin.clone(), grants)]));
    }

    pub fn revoke_all(&self) {
        self.set_grants(&[]);
    }

    pub fn revoke_everything(&self) {
        self.registry.replace(BTreeMap::new());
    }

    pub fn respond_pending(&self, method: &str, result: Result<Value, RpcError>) -> bool {
        let completion = {
            let mut state = self.shared.lock();
            let Some(position) = state
                .pending
                .iter()
                .position(|entry| entry.method == method && entry.result.is_none())
            else {
                return false;
            };
            let entry = state.remove_pending(position);
            PendingCompletion {
                index: entry.index,
                id: entry.id,
                method: entry.method,
                result,
            }
        };
        complete_pending(&self.host, &self.plugin, &self.shared, completion);
        true
    }

    pub fn release_ready_pending(&self) -> usize {
        let ready = self.shared.lock().take_ready_pending();
        let count = ready.len();
        for completion in ready {
            complete_pending(&self.host, &self.plugin, &self.shared, completion);
        }
        count
    }

    pub fn push_job_events(&self, job: u64, events: Vec<Value>) -> Result<(), RpcError> {
        let completion = {
            let mut state = self.shared.lock();
            let delivery = state.jobs.push_events(job, &events)?;
            delivery.and_then(|(poll_index, batch)| {
                let mut completion = state.take_pending_index(poll_index)?;
                completion.result = Ok(Value::Array(batch));
                Some(completion)
            })
        };
        if let Some(completion) = completion {
            complete_pending(&self.host, &self.plugin, &self.shared, completion);
        }
        Ok(())
    }

    pub fn queue_job_poll_error(&self, job: u64, error: RpcError) {
        let completion = {
            let mut state = self.shared.lock();
            let poll = state.jobs.take_pending_poll(job);
            match poll {
                Some(poll_index) => state.take_pending_index(poll_index).map(|mut completion| {
                    completion.result = Err(error);
                    completion
                }),
                None => {
                    state.jobs.queue_poll_error(job, error);
                    None
                }
            }
        };
        if let Some(completion) = completion {
            complete_pending(&self.host, &self.plugin, &self.shared, completion);
        }
    }

    pub fn shutdown(&mut self) {
        if self.driver.is_none() {
            return;
        }
        self.stop.store(true, Ordering::SeqCst);
        self.release_ready_pending();
        self.host.shutdown();
        if let Some(driver) = self.driver.take() {
            let _ = driver.join();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Drop for ScriptedHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}
