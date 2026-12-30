mod control;
mod events;
mod monitor;
mod open;
mod output;
mod sandbox;
mod stdin;
mod validate;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::capability::CapabilityRegistry;
use crate::environment::HostEnvironment;
use crate::host::{send_event, PluginHostEvent};
use crate::manifest::LoadedPlugin;
use crate::memory::PluginMemory;

use crate::protocol::{
    JobState, ProcessJobEvent, ProcessJobParams, ProcessOpenParams, ProcessOpenResult,
    ProcessSignal, ProcessSignalParams, ProcessStatusResult, ProcessWriteParams, RpcError,
    JOB_LIMIT, JOB_NOT_FOUND, MAX_JOB_STDIN_BYTES,
};
pub(crate) use sandbox::policy as sandbox_policy;

use self::control::{ensure_running, send_signal, set_state, terminate};
use self::events::JobEventQueue;
use self::monitor::{spawn_monitor, JobStatus};
use self::output::{spawn_output, OutputBudget, OutputStream, OutputTracker};
use self::stdin::StdinHandle;

const JOB_RETENTION: Duration = Duration::from_secs(300);
const OUTPUT_STREAMS: usize = 2;

pub(crate) struct JobManager {
    jobs: Mutex<BTreeMap<u64, JobHandle>>,
    next_job: AtomicU64,
    capabilities: CapabilityRegistry,
    environment: HostEnvironment,
    events: std::sync::mpsc::Sender<PluginHostEvent>,
    wake: std::sync::mpsc::Sender<()>,
    pool: kawi_process::ProcessPool,
}

#[derive(Clone)]
struct JobHandle {
    plugin: String,
    child: Arc<Mutex<Child>>,
    stdin: StdinHandle,
    status: Arc<Mutex<JobStatus>>,
    output: Arc<OutputBudget>,
    events: Arc<JobEventQueue>,
    slot: Arc<Mutex<Option<kawi_process::ProcessSlot>>>,
    job: u64,
    background: bool,
}

impl JobManager {
    #[cfg(test)]
    pub(crate) fn new(
        capabilities: CapabilityRegistry,
        environment: HostEnvironment,
        events: std::sync::mpsc::Sender<PluginHostEvent>,
        wake: std::sync::mpsc::Sender<()>,
    ) -> Self {
        Self::with_pool(
            capabilities,
            environment,
            events,
            wake,
            kawi_process::ProcessPool::new(crate::protocol::MAX_CHILD_PROCESSES_PER_PLUGIN),
        )
    }

    pub(crate) fn with_pool(
        capabilities: CapabilityRegistry,
        environment: HostEnvironment,
        events: std::sync::mpsc::Sender<PluginHostEvent>,
        wake: std::sync::mpsc::Sender<()>,
        pool: kawi_process::ProcessPool,
    ) -> Self {
        Self {
            jobs: Mutex::new(BTreeMap::new()),
            next_job: AtomicU64::new(1),
            capabilities,
            environment,
            events,
            wake,
            pool,
        }
    }

    #[cfg(test)]
    pub(crate) fn open(
        &self,
        plugin: &LoadedPlugin,
        params: ProcessOpenParams,
    ) -> Result<ProcessOpenResult, RpcError> {
        self.open_with_memory(plugin, params, PluginMemory::new())
    }

    pub(crate) fn open_with_memory(
        &self,
        plugin: &LoadedPlugin,
        params: ProcessOpenParams,
        memory: PluginMemory,
    ) -> Result<ProcessOpenResult, RpcError> {
        self.open_job(plugin, params, memory, false)
    }

    pub(crate) fn open_background(
        &self,
        plugin: &LoadedPlugin,
        params: ProcessOpenParams,
        memory: PluginMemory,
    ) -> Result<ProcessOpenResult, RpcError> {
        self.open_job(plugin, params, memory, true)
    }

    fn open_job(
        &self,
        plugin: &LoadedPlugin,
        params: ProcessOpenParams,
        memory: PluginMemory,
        background: bool,
    ) -> Result<ProcessOpenResult, RpcError> {
        self.prune();
        let slot = self
            .pool
            .acquire(&plugin.manifest.name)
            .ok_or_else(|| RpcError::child_process_limit(JOB_LIMIT, self.pool.limit()))?;
        let environment = self
            .environment
            .clone()
            .with_plugin_data(plugin.data_dir.clone());
        let (mut handle, stdout, stderr) = open::spawn(
            plugin,
            &self.capabilities,
            &environment,
            params,
            memory,
            background,
        )?;
        *lock(&handle.slot) = Some(slot);
        let job = self.next_job.fetch_add(1, Ordering::Relaxed);
        handle.job = job;
        let tracker = OutputTracker::new(OUTPUT_STREAMS);
        lock(&self.jobs).insert(job, handle.clone());
        spawn_output(
            stdout,
            &self.events,
            &self.wake,
            OutputStream {
                handle: handle.clone(),
                job,
                stream: crate::protocol::JobStream::Stdout,
                budget: Arc::clone(&handle.output),
                tracker: Arc::clone(&tracker),
            },
        );
        spawn_output(
            stderr,
            &self.events,
            &self.wake,
            OutputStream {
                handle: handle.clone(),
                job,
                stream: crate::protocol::JobStream::Stderr,
                budget: Arc::clone(&handle.output),
                tracker: Arc::clone(&tracker),
            },
        );
        spawn_monitor(&self.events, &self.wake, job, &handle, tracker);
        Ok(ProcessOpenResult { job })
    }

    pub(crate) fn write(&self, plugin: &str, params: ProcessWriteParams) -> Result<(), RpcError> {
        let handle = self.entry(plugin, params.job)?;
        ensure_running(&handle)?;
        if params.data.len() > MAX_JOB_STDIN_BYTES {
            return Err(RpcError::invalid_params(
                "job input exceeds the maximum size",
            ));
        }
        handle.stdin.write(params.data.into_bytes())
    }

    pub(crate) fn close_stdin(
        &self,
        plugin: &str,
        params: ProcessJobParams,
    ) -> Result<(), RpcError> {
        let handle = self.entry(plugin, params.job)?;
        handle.stdin.close()
    }

    pub(crate) fn signal(&self, plugin: &str, params: ProcessSignalParams) -> Result<(), RpcError> {
        let handle = self.entry(plugin, params.job)?;
        let mut child = lock(&handle.child);
        ensure_running(&handle)?;
        send_signal(&mut child, params.signal)?;
        if params.signal == ProcessSignal::Kill {
            set_state(&handle.status, JobState::Killed);
        }
        self.rearm_background(&handle);
        Ok(())
    }

    pub(crate) fn kill(&self, plugin: &str, params: ProcessJobParams) -> Result<(), RpcError> {
        let handle = self.entry(plugin, params.job)?;
        terminate(&handle);
        self.rearm_background(&handle);
        Ok(())
    }

    fn rearm_background(&self, handle: &JobHandle) {
        if handle.background && handle.events.rearm() {
            send_event(
                &self.events,
                &self.wake,
                PluginHostEvent::JobReady {
                    plugin: handle.plugin.clone(),
                    job: handle.job,
                },
            );
        }
    }

    pub(crate) fn cancel(&self, plugin: &str, params: ProcessJobParams) -> Result<(), RpcError> {
        let handle = self.entry(plugin, params.job)?;
        handle.events.discard();
        terminate(&handle);
        Ok(())
    }

    pub(crate) fn status(
        &self,
        plugin: &str,
        params: ProcessJobParams,
    ) -> Result<ProcessStatusResult, RpcError> {
        let handle = self.entry(plugin, params.job)?;
        let status = lock(&handle.status);
        Ok(ProcessStatusResult {
            state: status.state,
            exit_code: status.exit_code,
            signal: status.signal,
        })
    }

    pub(crate) fn poll(
        &self,
        plugin: &str,
        params: ProcessJobParams,
    ) -> Result<Vec<ProcessJobEvent>, RpcError> {
        let handle = self.entry(plugin, params.job)?;
        let (events, renotify) = if handle.background {
            handle
                .events
                .drain_background(crate::protocol::MAX_JOB_POLL_EVENTS)
        } else {
            (
                handle.events.drain(crate::protocol::MAX_JOB_POLL_EVENTS),
                false,
            )
        };
        if renotify {
            send_event(
                &self.events,
                &self.wake,
                PluginHostEvent::JobReady {
                    plugin: handle.plugin.clone(),
                    job: params.job,
                },
            );
        }
        Ok(events)
    }

    pub(crate) fn stop_plugin(&self, plugin: &str) {
        let removed = {
            let mut jobs = lock(&self.jobs);
            let mut removed = Vec::new();
            jobs.retain(|_, handle| {
                if handle.plugin == plugin {
                    removed.push(handle.clone());
                    false
                } else {
                    true
                }
            });
            removed
        };
        for handle in removed {
            handle.events.close();
            terminate(&handle);
        }
    }

    pub(crate) fn shutdown(&self) {
        let jobs = std::mem::take(&mut *lock(&self.jobs));
        for handle in jobs.into_values() {
            handle.events.close();
            terminate(&handle);
        }
    }

    fn entry(&self, plugin: &str, job: u64) -> Result<JobHandle, RpcError> {
        lock(&self.jobs)
            .get(&job)
            .filter(|handle| handle.plugin == plugin)
            .cloned()
            .ok_or_else(|| RpcError::new(JOB_NOT_FOUND, "unknown job"))
    }

    fn prune(&self) {
        let now = Instant::now();
        let mut removed = Vec::new();
        lock(&self.jobs).retain(|_, handle| {
            let status = lock(&handle.status);
            let keep = status
                .exited_at
                .is_none_or(|at| now.duration_since(at) < JOB_RETENTION);
            if !keep {
                removed.push(handle.clone());
            }
            keep
        });
        for handle in removed {
            handle.events.close();
        }
    }
}

impl Drop for JobManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl JobHandle {
    fn release_slot(&self) {
        let _ = lock(&self.slot).take();
    }

    fn state(&self) -> JobState {
        lock(&self.status).state
    }

    fn emit(
        &self,
        events: &std::sync::mpsc::Sender<PluginHostEvent>,
        wake: &std::sync::mpsc::Sender<()>,
        event: ProcessJobEvent,
    ) {
        let queued = if self.background {
            self.events.push_background(event.clone())
        } else {
            self.events.push(event.clone())
        };
        if self.background {
            if queued {
                send_event(
                    events,
                    wake,
                    PluginHostEvent::JobReady {
                        plugin: self.plugin.clone(),
                        job: self.job,
                    },
                );
            }
            return;
        }
        let notify = queued || matches!(event, ProcessJobEvent::Exited(_));
        if notify {
            send_event(
                events,
                wake,
                PluginHostEvent::JobEvent {
                    plugin: self.plugin.clone(),
                    event: event.name().to_string(),
                    payload: event.payload(),
                },
            );
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
