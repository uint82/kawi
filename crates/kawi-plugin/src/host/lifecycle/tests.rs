use super::*;
use crate::capability::{Capability, EffectiveCapabilities, Scope};
use crate::manifest::{PluginManifest, PluginRuntime};
use crate::protocol::{ProcessOpenParams, StdinMode, JOB_LIMIT};
use std::collections::BTreeMap;
use std::sync::mpsc;

#[cfg(feature = "wasm")]
use crate::protocol::InvocationContext;
#[cfg(feature = "wasm")]
use crate::NotifyOutcome;
#[cfg(feature = "wasm")]
use crate::PluginStatus;
#[cfg(feature = "wasm")]
use std::path::{Path, PathBuf};
#[cfg(feature = "wasm")]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(feature = "wasm")]
use std::time::{Duration, Instant};

#[cfg(feature = "wasm")]
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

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

#[cfg(feature = "wasm")]
struct WasmHost {
    host: PluginHost,
    events: mpsc::Receiver<PluginHostEvent>,
    capabilities: CapabilityRegistry,
    dir: PathBuf,
}

#[cfg(feature = "wasm")]
fn wasm_host() -> WasmHost {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "kawi-host-lifecycle-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wasm/autocmds.wasm");
    std::fs::copy(fixture, dir.join("plugin.wasm")).unwrap();
    let mut plugin = plugin();
    plugin.manifest.name = "echo".to_string();
    plugin.manifest.component = Some("plugin.wasm".to_string());
    plugin.path = dir.join("plugin.toml");
    plugin.dir = dir.clone();
    plugin.disabled_reason = None;
    let mut requests = toml::Table::new();
    for capability in [
        Capability::EditorAutocmds,
        Capability::EditorSchedule,
        Capability::EditorVariables,
        Capability::UiMessage,
    ] {
        requests.insert(capability.name().to_string(), toml::Value::Boolean(true));
    }
    plugin.manifest.capability_requests = crate::capability::parse_capability_requests(&requests).0;
    let capabilities = CapabilityRegistry::default();
    capabilities.replace(BTreeMap::from([(
        "echo".to_string(),
        EffectiveCapabilities {
            granted: BTreeMap::from([
                (Capability::EditorAutocmds, Scope::Unscoped),
                (Capability::EditorSchedule, Scope::Unscoped),
                (Capability::EditorVariables, Scope::Unscoped),
                (Capability::UiMessage, Scope::Unscoped),
            ]),
        },
    )]));
    let catalog = PluginCatalog {
        plugins: vec![plugin],
        warnings: Vec::new(),
    };
    let (events, receiver) = mpsc::channel();
    let (wake, _) = mpsc::channel();
    let host = PluginHost::start(
        &catalog,
        capabilities.clone(),
        HostEnvironment::default(),
        events,
        wake,
    );
    host.activate("echo").unwrap();
    wait_for_ready(&receiver);
    WasmHost {
        host,
        events: receiver,
        capabilities,
        dir,
    }
}

#[cfg(feature = "wasm")]
fn wait_for_ready(events: &mpsc::Receiver<PluginHostEvent>) {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            PluginHostEvent::StatusChanged {
                status: PluginStatus::Ready,
                ..
            } => return,
            PluginHostEvent::Log { line, .. } => panic!("plugin log: {line}"),
            _ => {}
        }
    }
}

#[cfg(feature = "wasm")]
fn revoke_lifecycle_capability(registry: &CapabilityRegistry, capability: Capability) {
    let mut effective = registry.get("echo");
    effective.granted.remove(&capability);
    registry.replace(BTreeMap::from([("echo".to_string(), effective)]));
}

#[cfg(feature = "wasm")]
fn next_host_message(
    events: &mpsc::Receiver<PluginHostEvent>,
) -> (serde_json::Value, serde_json::Value) {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            PluginHostEvent::HostRequest {
                id, method, params, ..
            } if method == "ui.message" => return (id, params["message"].clone()),
            PluginHostEvent::Log { line, .. } => panic!("plugin log: {line}"),
            _ => {}
        }
    }
}

#[cfg(feature = "wasm")]
fn next_host_invocation(events: &mpsc::Receiver<PluginHostEvent>) -> serde_json::Value {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        let event = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let PluginHostEvent::InvocationFinished { result, .. } = event {
            return result.unwrap();
        }
    }
}

#[cfg(feature = "wasm")]
#[test]
fn host_denies_a_revoked_autocmd_callback_before_queueing() {
    let fixture = wasm_host();
    revoke_lifecycle_capability(&fixture.capabilities, Capability::EditorAutocmds);
    assert_eq!(
        fixture
            .host
            .callback(
                "echo",
                7,
                "user",
                serde_json::json!({"name": "custom", "payload": "stale"}),
            )
            .unwrap(),
        NotifyOutcome::Denied
    );
    fixture
        .host
        .invoke(
            "echo",
            "last",
            serde_json::json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let (id, message) = next_host_message(&fixture.events);
    assert_eq!(message, serde_json::json!(""));
    fixture
        .host
        .respond("echo", id, Ok(serde_json::json!(null)))
        .unwrap();
    assert_eq!(next_host_invocation(&fixture.events), serde_json::json!(""));
    fixture.host.shutdown();
    let _ = std::fs::remove_dir_all(fixture.dir);
}

#[cfg(feature = "wasm")]
#[test]
fn host_denies_a_revoked_timer_callback_before_queueing() {
    let fixture = wasm_host();
    revoke_lifecycle_capability(&fixture.capabilities, Capability::EditorSchedule);
    assert_eq!(
        fixture
            .host
            .timer_callback("echo", 9, Some("stale".to_string()))
            .unwrap(),
        NotifyOutcome::Denied
    );
    fixture
        .host
        .invoke(
            "echo",
            "count",
            serde_json::json!([]),
            InvocationContext::redacted(),
        )
        .unwrap();
    let (id, message) = next_host_message(&fixture.events);
    assert_eq!(message, serde_json::json!("0"));
    fixture
        .host
        .respond("echo", id, Ok(serde_json::json!(null)))
        .unwrap();
    assert_eq!(
        next_host_invocation(&fixture.events),
        serde_json::json!("0")
    );
    fixture.host.shutdown();
    let _ = std::fs::remove_dir_all(fixture.dir);
}
