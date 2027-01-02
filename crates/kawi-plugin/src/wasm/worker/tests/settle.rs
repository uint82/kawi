use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;
use crate::capability::{parse_capability_requests, CapabilityRegistry, EffectiveCapabilities};

const COMPONENT: &str = "../../examples/plugins/fuzzy-finder/fuzzy-finder.wasm";
const CAPABILITIES: &str = r#"
"editor.commands" = true
"editor.keymaps" = true
"ui.message" = true
"ui.overlay" = true
"ui.prompt" = true
"ui.progress" = true
"process.spawn" = { commands = ["rg", "fd", "fdfind", "find", "where"] }
"fs.read" = { paths = ["$WORKSPACE"] }
"editor.buffers.write" = { paths = ["$WORKSPACE"] }
"editor.buffers" = true
"editor.control" = true
"editor.windows" = true
"#;
const REQUEST: u64 = 41;
const CANDIDATES: usize = 1500;
const JOB_ID: u64 = 1;
const OVERLAY_ID: u64 = 7;
const OVERLAY_WIDTH: u32 = 60;
const OVERLAY_HEIGHT: u32 = 12;
const SETTLE_TIMEOUT: Duration = Duration::from_secs(30);
const PARTIAL_STATUS: &str = "partial";
const COMPLETE_STATUS: &str = "complete";

#[derive(Default)]
struct Script {
    pending_poll: Option<Value>,
    pending_wait: Option<Value>,
    updates: Vec<Value>,
}

type Shared = Arc<(Mutex<Script>, Condvar)>;

struct Fixture {
    handle: Arc<WasmWorkerHandle>,
    shared: Shared,
    driver: Option<JoinHandle<()>>,
    dir: PathBuf,
}

impl Fixture {
    fn start() -> Self {
        let plugin = fuzzy_finder();
        let dir = plugin.dir.clone();
        let registry = grants(&plugin);
        let (events_tx, events_rx) = mpsc::channel();
        let (wake_tx, _wake_rx) = mpsc::channel();
        let handle = Arc::new(start_wasm_worker(
            plugin,
            registry,
            HostEnvironment::default(),
            events_tx,
            wake_tx,
        ));
        let shared = Arc::new((Mutex::new(Script::default()), Condvar::new()));
        let driver = spawn_driver(Arc::clone(&handle), events_rx, Arc::clone(&shared));
        handle
            .invoke(
                REQUEST,
                "find-files".to_string(),
                json!(null),
                InvocationContext::redacted(),
            )
            .unwrap();
        Self {
            handle,
            shared,
            driver: Some(driver),
            dir,
        }
    }

    fn settle(&self, message: &str) {
        assert!(
            self.handle.wait_until_settled(REQUEST, SETTLE_TIMEOUT),
            "{message}"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.handle.shutdown();
        if let Some(driver) = self.driver.take() {
            let _ = driver.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_self_waking_filter_settles_only_after_its_last_slice() {
    let fixture = Fixture::start();
    fixture.settle("finder did not settle after startup");
    wait_for_pending(&fixture.shared);
    let before = lock(&fixture.shared).updates.len();
    push_listing(&fixture.handle, &fixture.shared);
    fixture.settle("finder did not settle after the listing");
    assert_filtered_after_last_slice(&fixture.shared, before);
}

fn assert_filtered_after_last_slice(shared: &Shared, before: usize) {
    let script = lock(shared);
    let updates = &script.updates[before..];
    assert!(
        updates
            .iter()
            .any(|update| status(update).is_some_and(|text| text.contains(PARTIAL_STATUS))),
        "filter did not publish an intermediate slice: {updates:?}"
    );
    let final_status = status(updates.last().expect("final filter update")).unwrap_or_default();
    let matches = format!("{CANDIDATES} matches");
    assert!(
        final_status.contains(COMPLETE_STATUS) && final_status.contains(&matches),
        "settled before the final filter slice: {final_status}"
    );
    assert!(
        script.pending_wait.is_some(),
        "finder was not waiting for input"
    );
}

fn fuzzy_finder() -> LoadedPlugin {
    let mut plugin = plugin_with("echo.wasm");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(COMPONENT);
    std::fs::copy(source, plugin.dir.join("plugin.wasm")).unwrap();
    plugin.manifest.name = "fuzzy-finder".to_string();
    plugin.manifest.timeout_ms = 5_000;
    let table: toml::Table = toml::from_str(CAPABILITIES).unwrap();
    plugin.manifest.capability_requests = parse_capability_requests(&table).0;
    plugin
}

fn grants(plugin: &LoadedPlugin) -> CapabilityRegistry {
    let granted = plugin
        .manifest
        .capability_requests
        .iter()
        .map(|(capability, scope)| (capability, scope.clone()))
        .collect();
    let registry = CapabilityRegistry::default();
    registry.replace(BTreeMap::from([(
        plugin.manifest.name.clone(),
        EffectiveCapabilities { granted },
    )]));
    registry
}

fn spawn_driver(
    handle: Arc<WasmWorkerHandle>,
    events: Receiver<PluginHostEvent>,
    shared: Shared,
) -> JoinHandle<()> {
    thread::spawn(move || {
        for event in events {
            if let PluginHostEvent::HostRequest {
                id, method, params, ..
            } = event
            {
                respond(&handle, &shared, id, &method, params);
            }
        }
    })
}

fn respond(handle: &WasmWorkerHandle, shared: &Shared, id: Value, method: &str, params: Value) {
    let result = match method {
        // Cancellation is a notification with no request id and no reply to wait for.
        "process.cancel" => return,
        "command.register" => command_registration(&params),
        "keymap.set" => keymap(&params),
        "ui.message" => Ok(json!(null)),
        "process.open" => Ok(json!({ "job": JOB_ID })),
        "process.poll" => return hold_poll(handle, shared, id),
        "process.status" => Ok(json!({
            "state": "exited",
            "exit_code": 0,
            "signal": null,
        })),
        "process.kill" => Ok(json!(null)),
        "ui.overlay_open" => Ok(json!({
            "overlay": OVERLAY_ID,
            "width": OVERLAY_WIDTH,
            "height": OVERLAY_HEIGHT,
        })),
        "ui.overlay_update" => {
            lock(shared).updates.push(params);
            Ok(json!(null))
        }
        "ui.overlay_wait" => return hold_wait(handle, shared, id),
        other => panic!("unexpected host method: {other}"),
    };
    handle.respond(id, result).unwrap();
}

fn command_registration(params: &Value) -> Result<Value, RpcError> {
    let id = params["id"].as_str().unwrap_or_default();
    Ok(json!({
        "id": id,
        "name": format!("fuzzy-finder.{id}"),
        "title": params["title"],
        "description": params["description"].as_str().unwrap_or_default(),
        "aliases": params["aliases"],
    }))
}

fn keymap(params: &Value) -> Result<Value, RpcError> {
    Ok(json!({
        "mode": params["mode"],
        "keys": params["keys"],
        "command": params["command"],
        "description": params["description"],
    }))
}

fn hold_poll(handle: &WasmWorkerHandle, shared: &Shared, id: Value) {
    handle.hold_request(id.as_u64().expect("poll id"));
    let mut script = lock(shared);
    assert!(script.pending_poll.is_none(), "duplicate process.poll");
    script.pending_poll = Some(id);
    shared.1.notify_all();
}

fn hold_wait(handle: &WasmWorkerHandle, shared: &Shared, id: Value) {
    handle.hold_request(id.as_u64().expect("wait id"));
    let mut script = lock(shared);
    assert!(script.pending_wait.is_none(), "duplicate ui.overlay_wait");
    script.pending_wait = Some(id);
    shared.1.notify_all();
}

fn wait_for_pending(shared: &Shared) {
    let deadline = Instant::now() + SETTLE_TIMEOUT;
    let mut script = lock(shared);
    while script.pending_poll.is_none() || script.pending_wait.is_none() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "startup requests did not become pending"
        );
        script = shared
            .1
            .wait_timeout(script, remaining)
            .unwrap_or_else(|error| error.into_inner())
            .0;
    }
}

fn push_listing(handle: &WasmWorkerHandle, shared: &Shared) {
    let id = lock(shared)
        .pending_poll
        .take()
        .expect("pending process.poll");
    let listing: String = (0..CANDIDATES)
        .map(|index| format!("file-{index}.txt\0"))
        .collect();
    let batch = vec![
        json!({
            "event": "job_output",
            "payload": {
                "job": JOB_ID,
                "stream": "stdout",
                "data": listing,
                "truncated": false,
            },
        }),
        json!({
            "event": "job_exited",
            "payload": {
                "job": JOB_ID,
                "state": "exited",
                "exit_code": 0,
                "signal": null,
            },
        }),
    ];
    handle.respond(id, Ok(Value::Array(batch))).unwrap();
}

fn status(update: &Value) -> Option<&str> {
    update["status"].as_str()
}

fn lock(shared: &Shared) -> MutexGuard<'_, Script> {
    shared.0.lock().unwrap_or_else(|error| error.into_inner())
}
