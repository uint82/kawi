use std::fs;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use serde_json::Value;

use kawi_plugin::{
    load_catalog, Capability, InvocationContext, NotifyOutcome, PluginError, PluginStatus,
    Position, ScriptedHost,
};

#[cfg(feature = "wasm")]
use super::super::scenario::Behavior;
use super::super::scenario::{NetworkTarget, Scenario};
use super::fixtures::{temp_root, write_manifest, ManifestSpec};
use super::model::{Policy, Runtime};
use super::network::{network_grants, network_setup, remove_network_script};
use super::responder::ConformanceResponder;
use super::{INVOCATION_TIMEOUT, PLUGIN_NAME, START_TIMEOUT, STATUS_POLL};

pub(crate) struct ConformanceHost {
    pub(crate) runtime: Runtime,
    pub(crate) scenario: &'static str,
    #[cfg(feature = "wasm")]
    pub(crate) behavior: Behavior,
    pub(crate) root: PathBuf,
    pub(crate) core: ScriptedHost,
    pub(crate) policy: Arc<Mutex<Policy>>,
    pub(crate) network_allowed: Option<SocketAddr>,
    pub(crate) network_denied: Option<SocketAddr>,
    network_hostname: Option<String>,
    network_script: Option<String>,
    network_listeners: Option<(TcpListener, TcpListener)>,
}

impl ConformanceHost {
    pub(crate) fn start(runtime: Runtime, scenario: &Scenario) -> Self {
        let root = temp_root();
        let config = root.join("config");
        let plugins = root.join("plugins");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&plugins).unwrap();
        let network = network_setup(&root, scenario);
        write_manifest(
            &plugins,
            ManifestSpec {
                scenario,
                network: network.setup.as_ref(),
            },
        );
        let catalog = load_catalog(&plugins);
        if !scenario.behavior.expects_load_warning() {
            assert!(catalog.warnings.is_empty(), "{:?}", catalog.warnings);
        }
        let mut policy = Policy::new();
        policy.state_text = scenario.behavior.trim_text().map(str::to_string);
        #[cfg(feature = "wasm")]
        if scenario.behavior == Behavior::FuzzyFinder {
            policy.fuzzy = Some(super::fuzzy::FuzzyScript::new());
        }
        #[cfg(feature = "wasm")]
        if scenario.behavior == Behavior::Surround {
            let super::super::scenario::Action::Surround(action) = scenario.action else {
                unreachable!("surround behavior with non-surround action");
            };
            policy.surround = Some(super::surround::SurroundScript::new(action));
        }
        let policy = Arc::new(Mutex::new(policy));
        let responder = ConformanceResponder {
            policy: Arc::clone(&policy),
        };
        let core = match ScriptedHost::builder(plugins.join(PLUGIN_NAME))
            .responder(responder)
            .start()
        {
            Ok(core) => core,
            Err(error) => {
                remove_network_script(network.script.as_ref());
                let _ = fs::remove_dir_all(&root);
                panic!("cannot start scripted host: {error}");
            }
        };
        match &network.setup {
            Some(setup) => core.replace_grants(network_grants(setup)),
            None => core.set_grants(scenario.grants),
        }
        Self {
            runtime,
            scenario: scenario.id,
            #[cfg(feature = "wasm")]
            behavior: scenario.behavior,
            root,
            core,
            policy,
            network_allowed: network.allowed,
            network_denied: network.denied,
            network_hostname: network.hostname,
            network_script: network.script,
            network_listeners: network.listeners,
        }
    }

    pub(crate) fn activate_ready(&self) {
        self.core.activate().expect("activate conformance plugin");
        self.wait_ready();
    }

    pub(crate) fn wait_ready(&self) {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            match self.core.status() {
                Some(PluginStatus::Ready) => return,
                Some(PluginStatus::Disabled) | Some(PluginStatus::Error(_)) => {
                    panic!(
                        "{}: plugin did not start: {}",
                        self.label(),
                        self.describe()
                    )
                }
                _ if Instant::now() >= deadline => {
                    panic!(
                        "{}: plugin did not become ready: {}",
                        self.label(),
                        self.describe()
                    )
                }
                _ => thread::sleep(STATUS_POLL),
            }
        }
    }

    pub(crate) fn revoke_all(&self) {
        self.core.revoke_all();
    }

    pub(crate) fn revoke_everything(&self) {
        self.core.revoke_everything();
    }

    pub(crate) fn set_grants(&self, capabilities: &[Capability]) {
        self.core.set_grants(capabilities);
    }

    pub(crate) fn invoke(&self, command: &str, args: Value) -> Result<Value, PluginError> {
        match self.start_invocation(command, args) {
            Ok(request) => self.wait_for_finished(request),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn start_invocation(&self, command: &str, args: Value) -> Result<u64, PluginError> {
        self.core.start_invocation(command, args, context())
    }

    pub(crate) fn wait_for_finished(&self, request: u64) -> Result<Value, PluginError> {
        match self.core.wait_for_finished(request, INVOCATION_TIMEOUT) {
            Ok(result) => result,
            Err(error) => panic!("{}: invocation {request} timed out: {error}", self.label()),
        }
    }

    pub(crate) fn restart(&self) {
        self.core.restart().expect("restart conformance plugin");
    }

    pub(crate) fn notify(&self, event: &str, payload: Value) -> NotifyOutcome {
        self.core
            .notify(event, payload)
            .expect("notify conformance plugin")
    }

    pub(crate) fn accept_allowed(&self) -> std::io::Result<TcpStream> {
        let (listener, _) = self
            .network_listeners
            .as_ref()
            .expect("network scenario has no listener");
        listener.accept().map(|(stream, _)| stream)
    }

    pub(crate) fn network_target(&self, target: NetworkTarget) -> String {
        let allowed = self
            .network_allowed
            .expect("network scenario has no allowed address");
        let denied = self
            .network_denied
            .expect("network scenario has no denied address");
        match target {
            NetworkTarget::Allowed => allowed.to_string(),
            NetworkTarget::Denied => denied.to_string(),
            NetworkTarget::Hostname => self
                .network_hostname
                .clone()
                .expect("network scenario has no hostname"),
            NetworkTarget::OtherHostname => "example.com:443".to_string(),
            NetworkTarget::PublicIp => "8.8.8.8:443".to_string(),
            NetworkTarget::Mapped => format!("[::ffff:127.0.0.1]:{}", allowed.port()),
            NetworkTarget::LinkLocal => format!("169.254.169.254:{}", allowed.port()),
            NetworkTarget::Loopback => format!("[::1]:{}", allowed.port()),
        }
    }

    pub(crate) fn label(&self) -> String {
        format!("{:?} {}", self.runtime, self.scenario)
    }

    fn describe(&self) -> String {
        let observation = self.observation();
        format!(
            "status {:?}, logs {:?}",
            self.core.status(),
            observation.logs
        )
    }
}

impl Drop for ConformanceHost {
    fn drop(&mut self) {
        self.release_host_responses();
        remove_network_script(self.network_script.as_ref());
        self.core.shutdown();
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn context() -> InvocationContext {
    InvocationContext {
        buffer: 1,
        revision: 7,
        path: Some("/tmp/conformance.rs".to_string()),
        language: Some("rust".to_string()),
        mode: "normal".to_string(),
        cursor: Position {
            line: 0,
            byte_column: 0,
        },
        selection: None,
    }
}
