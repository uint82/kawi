use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;

use kawi_plugin::{Capability, EffectiveCapabilities, Scope};

#[cfg(all(feature = "wasm-test-network", debug_assertions))]
use super::super::scenario::resolver_script;
use super::super::scenario::{network_endpoint, Scenario};
use super::fixtures::NetworkSetup;

pub(super) struct NetworkHarness {
    pub(super) setup: Option<NetworkSetup>,
    pub(super) hostname: Option<String>,
    pub(super) script: Option<String>,
    pub(super) listeners: Option<(TcpListener, TcpListener)>,
    pub(super) allowed: Option<SocketAddr>,
    pub(super) denied: Option<SocketAddr>,
}

pub(super) fn network_setup(root: &Path, scenario: &Scenario) -> NetworkHarness {
    if !scenario.behavior.is_network() {
        return NetworkHarness {
            setup: None,
            hostname: None,
            script: None,
            listeners: None,
            allowed: None,
            denied: None,
        };
    }
    let allowed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let denied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let allowed_address = allowed.local_addr().unwrap();
    let denied_address = denied.local_addr().unwrap();
    let hostname = network_endpoint(scenario.id, allowed_address.port());
    let setup = NetworkSetup::new(
        root.to_path_buf(),
        scenario,
        allowed_address,
        hostname.clone(),
    );
    let script = install_network_script(scenario);
    NetworkHarness {
        setup: Some(setup),
        hostname: Some(hostname),
        script,
        listeners: Some((allowed, denied)),
        allowed: Some(allowed_address),
        denied: Some(denied_address),
    }
}

#[cfg(all(feature = "wasm-test-network", debug_assertions))]
fn install_network_script(scenario: &Scenario) -> Option<String> {
    let script = resolver_script(scenario.id)?;
    let answers = script
        .answers
        .iter()
        .map(|answer| {
            answer
                .iter()
                .map(|address| {
                    address
                        .parse::<SocketAddr>()
                        .expect("resolver script address")
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    kawi_plugin::install_resolver_script(script.host, answers);
    Some(script.host.to_string())
}

#[cfg(not(all(feature = "wasm-test-network", debug_assertions)))]
fn install_network_script(_scenario: &Scenario) -> Option<String> {
    None
}

pub(super) fn remove_network_script(host: Option<&String>) {
    #[cfg(all(feature = "wasm-test-network", debug_assertions))]
    if let Some(host) = host {
        kawi_plugin::remove_resolver_script(host);
    }
    #[cfg(not(all(feature = "wasm-test-network", debug_assertions)))]
    let _ = host;
}

pub(super) fn network_grants(network: &NetworkSetup) -> EffectiveCapabilities {
    let mut granted = BTreeMap::new();
    granted.insert(
        Capability::FsRead,
        Scope::Paths(vec![network.workspace.display().to_string()]),
    );
    if let Some(grant) = &network.grant {
        granted.insert(Capability::NetConnect, Scope::Hosts(vec![grant.clone()]));
    }
    EffectiveCapabilities { granted }
}
