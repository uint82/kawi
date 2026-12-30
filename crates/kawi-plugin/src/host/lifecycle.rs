use std::collections::HashMap;
use std::sync::mpsc::Sender;

use crate::capability::CapabilityRegistry;
use crate::environment::HostEnvironment;
use crate::error::PluginError;
use crate::manifest::{LoadedPlugin, PluginCatalog};
use crate::memory::PluginMemory;

use super::host_worker::HostWorker;
use super::wasm::wasm_worker;
use super::{PluginHost, PluginHostEvent};
use crate::jobs::JobManager;
use crate::protocol::MAX_CHILD_PROCESSES_PER_PLUGIN;
use kawi_process::ProcessPool;

impl PluginHost {
    pub fn start(
        catalog: &PluginCatalog,
        capabilities: CapabilityRegistry,
        environment: HostEnvironment,
        events: Sender<PluginHostEvent>,
        wake: Sender<()>,
    ) -> Self {
        let pool = ProcessPool::new(MAX_CHILD_PROCESSES_PER_PLUGIN);
        let memory: HashMap<String, PluginMemory> = catalog
            .plugins
            .iter()
            .map(|plugin| (plugin.manifest.name.clone(), PluginMemory::new()))
            .collect();
        let workers = build_workers(
            &catalog.plugins,
            &HostContext {
                capabilities: &capabilities,
                environment: &environment,
                events: &events,
                wake: &wake,
                pool: &pool,
                memory: &memory,
            },
        );
        let plugins = catalog
            .plugins
            .iter()
            .map(|plugin| (plugin.manifest.name.clone(), plugin.clone()))
            .collect();
        let jobs = JobManager::with_pool(
            capabilities.clone(),
            environment.clone(),
            events.clone(),
            wake.clone(),
            pool.clone(),
        );
        let host = Self {
            workers,
            plugins,
            jobs,
            capabilities,
            next_request: std::sync::atomic::AtomicU64::new(1),
            environment,
            events,
            wake,
            pool,
            memory,
            pending_job_callbacks: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        };
        host.activate_startup(catalog, None);
        host
    }

    pub fn reload(
        &mut self,
        catalog: &PluginCatalog,
        plugin: Option<&str>,
    ) -> Result<(), PluginError> {
        match plugin {
            Some(name) => self.reload_plugin(catalog, name),
            None => {
                self.jobs.shutdown();
                for worker in self.workers.values() {
                    worker.shutdown();
                }
                for plugin in &catalog.plugins {
                    self.memory.entry(plugin.manifest.name.clone()).or_default();
                }
                self.workers = build_workers(
                    &catalog.plugins,
                    &HostContext {
                        capabilities: &self.capabilities,
                        environment: &self.environment,
                        events: &self.events,
                        wake: &self.wake,
                        pool: &self.pool,
                        memory: &self.memory,
                    },
                );
                self.plugins = catalog
                    .plugins
                    .iter()
                    .map(|plugin| (plugin.manifest.name.clone(), plugin.clone()))
                    .collect();
                self.pending_job_callbacks
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .clear();
                self.activate_startup(catalog, None);
                Ok(())
            }
        }
    }

    fn reload_plugin(&mut self, catalog: &PluginCatalog, name: &str) -> Result<(), PluginError> {
        let plugin = catalog
            .plugins
            .iter()
            .find(|plugin| plugin.manifest.name == name)
            .ok_or_else(|| PluginError::Spawn(format!("unknown plugin: {name}")))?;
        self.stop(name);
        self.plugins.insert(name.to_string(), plugin.clone());
        self.memory.entry(name.to_string()).or_default();
        let worker = build_worker(
            plugin,
            &HostContext {
                capabilities: &self.capabilities,
                environment: &self.environment,
                events: &self.events,
                wake: &self.wake,
                pool: &self.pool,
                memory: &self.memory,
            },
        );
        self.workers.insert(name.to_string(), worker);
        self.activate_startup(catalog, Some(name));
        Ok(())
    }

    pub fn stop(&mut self, plugin: &str) {
        self.stop_jobs(plugin);
        self.clear_job_callbacks(plugin);
        if let Some(worker) = self.workers.remove(plugin) {
            worker.shutdown();
        }
        self.plugins.remove(plugin);
    }

    fn activate_startup(&self, catalog: &PluginCatalog, plugin: Option<&str>) {
        for plugin in catalog
            .plugins
            .iter()
            .filter(|item| plugin.is_none_or(|name| item.manifest.name == name))
        {
            if plugin
                .manifest
                .activation_events
                .iter()
                .any(|event| event.event == "on_startup")
            {
                if let Some(worker) = self.workers.get(&plugin.manifest.name) {
                    let _ = worker.activate();
                }
            }
        }
    }
}

struct HostContext<'a> {
    capabilities: &'a CapabilityRegistry,
    environment: &'a HostEnvironment,
    events: &'a Sender<PluginHostEvent>,
    wake: &'a Sender<()>,
    pool: &'a ProcessPool,
    memory: &'a HashMap<String, PluginMemory>,
}

fn build_workers(
    plugins: &[LoadedPlugin],
    context: &HostContext<'_>,
) -> HashMap<String, HostWorker> {
    plugins
        .iter()
        .map(|plugin| {
            let name = plugin.manifest.name.clone();
            let worker = build_worker(plugin, context);
            (name, worker)
        })
        .collect()
}

fn build_worker(plugin: &LoadedPlugin, context: &HostContext<'_>) -> HostWorker {
    wasm_worker(
        plugin.clone(),
        context.capabilities,
        context.environment,
        context.events,
        context.wake,
        context.pool,
        context
            .memory
            .get(&plugin.manifest.name)
            .cloned()
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests;
