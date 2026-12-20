use super::*;
use crate::capability::{Capability, EffectiveCapabilities, Scope};
use crate::manifest::{PluginManifest, PluginRuntime};
use crate::protocol::{ProcessOpenParams, StdinMode, JOB_LIMIT};
use std::collections::BTreeMap;
use std::sync::mpsc;

fn plugin() -> LoadedPlugin {
    LoadedPlugin {
        manifest: PluginManifest {
            name: "jobber".to_string(),
            version: "0.1.0".to_string(),
            protocol: 1,
            description: String::new(),
            runtime: PluginRuntime::Wasm,
            component: None,
            sha256: None,
            timeout_ms: 1_000,
            decorations: Vec::new(),
            settings: Default::default(),
            commands: Vec::new(),
            subscribes: Vec::new(),
            debounce: Default::default(),
            activation_events: Vec::new(),
            capabilities: toml::Table::new(),
            capability_requests: Default::default(),
        },
        dir: std::env::temp_dir(),
        path: std::env::temp_dir().join("plugin.toml"),
        computed_hash: None,
        disabled_reason: Some("disabled for the test".to_string()),
        data_dir: None,
    }
}

fn registry() -> CapabilityRegistry {
    let registry = CapabilityRegistry::default();
    registry.replace(BTreeMap::from([(
        "jobber".to_string(),
        EffectiveCapabilities {
            granted: BTreeMap::from([(
                Capability::ProcessSpawn,
                Scope::Commands(vec!["/bin/sh".to_string()]),
            )]),
        },
    )]));
    registry
}

fn params() -> ProcessOpenParams {
    ProcessOpenParams {
        command: "/bin/sh".to_string(),
        args: Vec::new(),
        cwd: None,
        env: BTreeMap::new(),
        stdin: StdinMode::Null,
    }
}

#[test]
fn jobs_share_the_host_process_pool() {
    let (events, _receiver) = mpsc::channel();
    let (wake, _) = mpsc::channel();
    let catalog = PluginCatalog {
        plugins: vec![plugin()],
        warnings: Vec::new(),
    };
    let host = PluginHost::start(
        &catalog,
        registry(),
        HostEnvironment::default(),
        events,
        wake,
    );
    let pool = host.process_pool();
    let held = (0..MAX_CHILD_PROCESSES_PER_PLUGIN)
        .map(|_| pool.acquire("jobber").expect("slot"))
        .collect::<Vec<_>>();
    let error = host.open_job("jobber", params()).unwrap_err();
    assert_eq!(error.code, JOB_LIMIT);
    assert!(error.message.contains("16 direct child"));
    drop(held);
    assert!(host.open_job("jobber", params()).is_ok());
    host.shutdown();
}
