use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use crate::capability::{
    Capability, CapabilityRegistry, CapabilityRequests, EffectiveCapabilities,
};
use serde_json::Value;

use crate::environment::HostEnvironment;
use crate::error::PluginError;
use crate::host::{InvocationSettle, PluginHost};
use crate::manifest::{load_plugin, LoadedPlugin, PluginCatalog, PluginWarning};

use super::driver::{Driver, HostPaths, HostResponder};
use super::state::CoreShared;
use super::{ScriptedHost, ScriptedHostError, SettleOutcome};

static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);

pub struct ScriptedHostBuilder {
    plugin_dir: PathBuf,
    responder: Option<Box<dyn HostResponder>>,
    revoked: Vec<Capability>,
}

impl ScriptedHostBuilder {
    pub(super) fn new(plugin_dir: PathBuf) -> Self {
        Self {
            plugin_dir,
            responder: None,
            revoked: Vec::new(),
        }
    }

    pub fn responder(mut self, responder: impl HostResponder) -> Self {
        self.responder = Some(Box::new(responder));
        self
    }

    pub fn revoke(mut self, capabilities: &[Capability]) -> Self {
        self.revoked.extend_from_slice(capabilities);
        self
    }

    pub fn start(self) -> Result<ScriptedHost, ScriptedHostError> {
        ScriptedHost::start(self.plugin_dir, self.responder, &self.revoked)
    }
}

impl ScriptedHost {
    fn start(
        plugin_dir: PathBuf,
        mut responder: Option<Box<dyn HostResponder>>,
        revoked: &[Capability],
    ) -> Result<Self, ScriptedHostError> {
        let selected = select_plugin(&plugin_dir, load_plugin(&plugin_dir))?;
        let SelectedPlugin {
            mut plugin,
            declared,
            warnings,
        } = selected;
        validate_revoked(&declared, revoked)?;
        let plugin_name = plugin.manifest.name.clone();
        let plugin_dir = plugin.dir.clone();
        let root = create_root()?;
        let workspace = root.join("workspace");
        let config = root.join("config");
        let home = root.join("home");
        let plugin_data = root.join("plugin-data");
        let environment = match prepare_environment(&workspace, &config, &home, &plugin_data) {
            Ok(environment) => environment,
            Err(error) => {
                let _ = fs::remove_dir_all(&root);
                return Err(error.into());
            }
        };
        let plugin_data_dir = plugin_data.join(&plugin_name);
        plugin.data_dir = Some(plugin_data_dir.clone());
        let paths = HostPaths {
            plugin_dir: plugin_dir.clone(),
            workspace: workspace.clone(),
            config: config.clone(),
            home: home.clone(),
            plugin_data: plugin_data_dir,
        };
        if let Some(responder) = responder.as_mut() {
            responder.configure(&paths);
        }
        let catalog = PluginCatalog {
            plugins: vec![plugin],
            warnings: Vec::new(),
        };
        let registry = CapabilityRegistry::default();
        registry.replace(default_grants(&plugin_name, &declared, revoked));
        let (event_tx, events) = mpsc::channel();
        let (wake, wake_rx) = mpsc::channel();
        let host = Arc::new(PluginHost::start(
            &catalog,
            registry.clone(),
            environment,
            event_tx,
            wake,
        ));
        let shared = Arc::new(CoreShared::default());
        let stop = Arc::new(AtomicBool::new(false));
        let driver = Driver {
            host: Arc::clone(&host),
            plugin: plugin_name.clone(),
            registry: registry.clone(),
            shared: Arc::clone(&shared),
            responder,
        };
        let thread_stop = Arc::clone(&stop);
        let driver = match thread::Builder::new()
            .name("kawi-scripted-driver".to_string())
            .spawn(move || driver.run(events, thread_stop))
        {
            Ok(driver) => driver,
            Err(error) => {
                host.shutdown();
                let _ = fs::remove_dir_all(&root);
                return Err(ScriptedHostError::Io(error));
            }
        };
        Ok(Self {
            plugin: plugin_name,
            root,
            plugin_dir,
            workspace,
            config,
            home,
            plugin_data,
            warnings,
            declared,
            host,
            registry,
            shared,
            stop,
            driver: Some(driver),
            _wake: wake_rx,
        })
    }

    pub fn wait_for_finished(
        &self,
        request: u64,
        timeout: Duration,
    ) -> Result<Result<Value, PluginError>, ScriptedHostError> {
        self.shared
            .wait_for_finished(request, timeout)
            .ok_or(ScriptedHostError::TimedOut)
    }

    pub fn wait_until_settled(&self, request: u64, timeout: Duration) -> SettleOutcome {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(result) = self.shared.finished(request) {
                return SettleOutcome::Finished(result);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return SettleOutcome::TimedOut;
            }
            match self
                .host
                .settle_invocation(&self.plugin, request, remaining)
            {
                InvocationSettle::Settled => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if self.host.flush_events(remaining).is_err() {
                        return SettleOutcome::TimedOut;
                    }
                    return match self.shared.finished(request) {
                        Some(result) => SettleOutcome::Finished(result),
                        None => SettleOutcome::Waiting,
                    };
                }
                InvocationSettle::Finished => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    return match self.shared.wait_for_finished(request, remaining) {
                        Some(result) => SettleOutcome::Finished(result),
                        None => SettleOutcome::TimedOut,
                    };
                }
                InvocationSettle::TimedOut => {
                    if Instant::now() >= deadline {
                        return SettleOutcome::TimedOut;
                    }
                }
            }
        }
    }
}

struct SelectedPlugin {
    plugin: LoadedPlugin,
    declared: CapabilityRequests,
    warnings: Vec<PluginWarning>,
}

fn select_plugin(
    plugin_dir: &Path,
    catalog: PluginCatalog,
) -> Result<SelectedPlugin, ScriptedHostError> {
    match catalog.plugins.len() {
        0 => Err(load_failure(plugin_dir, &catalog.warnings)),
        1 => {
            let plugin = catalog.plugins.into_iter().next().expect("one plugin");
            let declared = plugin.manifest.capability_requests.clone();
            Ok(SelectedPlugin {
                plugin,
                declared,
                warnings: catalog.warnings,
            })
        }
        count => Err(ScriptedHostError::MultiplePlugins(count)),
    }
}

fn load_failure(plugin_dir: &Path, warnings: &[PluginWarning]) -> ScriptedHostError {
    if warnings.is_empty() {
        return ScriptedHostError::NoPlugin(plugin_dir.to_path_buf());
    }
    let messages = warnings
        .iter()
        .map(PluginWarning::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    ScriptedHostError::LoadFailure(messages)
}

fn validate_revoked(
    declared: &CapabilityRequests,
    revoked: &[Capability],
) -> Result<(), ScriptedHostError> {
    if let Some(capability) = revoked
        .iter()
        .find(|capability| !declared.contains(**capability))
    {
        return Err(ScriptedHostError::UndeclaredCapability(*capability));
    }
    Ok(())
}

fn default_grants(
    plugin: &str,
    declared: &CapabilityRequests,
    revoked: &[Capability],
) -> BTreeMap<String, EffectiveCapabilities> {
    let granted = declared
        .iter()
        .filter(|(capability, _)| {
            *capability != Capability::NetConnect && !revoked.contains(capability)
        })
        .map(|(capability, scope)| (capability, scope.clone()))
        .collect();
    BTreeMap::from([(plugin.to_string(), EffectiveCapabilities { granted })])
}

fn create_root() -> Result<PathBuf, ScriptedHostError> {
    let id = NEXT_ROOT.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("kawi-scripted-{}-{id}", std::process::id()));
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn prepare_environment(
    workspace: &Path,
    config: &Path,
    home: &Path,
    plugin_data: &Path,
) -> Result<HostEnvironment, std::io::Error> {
    fs::create_dir_all(workspace)?;
    fs::create_dir_all(config)?;
    fs::create_dir_all(home)?;
    let environment = HostEnvironment {
        workspace: Some(workspace.to_path_buf()),
        config: Some(config.to_path_buf()),
        home: Some(home.to_path_buf()),
        plugin_data: Some(plugin_data.to_path_buf()),
    };
    environment.ensure_plugin_data()?;
    Ok(environment)
}
