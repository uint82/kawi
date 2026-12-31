use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use kawi_plugin::{HostResponder, InvocationContext, PluginStatus, ScriptReply, ScriptedHost};

pub(super) const TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const JOB: u64 = 7;
pub(super) const EDITOR_READ: &str = "[capabilities]\n\"editor.read\" = true\n";
pub(super) const JOB_CAPABILITIES: &str = "[capabilities]\n\"process.spawn\" = { commands = [\"/bin/sh\", \"/bin/cat\", \"/bin/sleep\"] }\n\"ui.message\" = true\n";
pub(super) static NEXT_DIR: AtomicUsize = AtomicUsize::new(1);

pub(super) struct Fixture {
    pub(super) host: ScriptedHost,
    pub(super) root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub(super) struct Script<F>(pub(super) F);

impl<F> HostResponder for Script<F>
where
    F: FnMut(&str, &Value) -> Option<ScriptReply> + Send + 'static,
{
    fn reply(&mut self, method: &str, params: &Value) -> Option<ScriptReply> {
        (self.0)(method, params)
    }
}

pub(super) fn start(fixture: &str, capabilities: &str, responder: impl HostResponder) -> Fixture {
    let id = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("kawi-scripted-test-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join("plugin");
    fs::create_dir_all(&dir).unwrap();
    let bytes = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/wasm")
            .join(fixture),
    )
    .unwrap();
    fs::write(dir.join("plugin.wasm"), &bytes).unwrap();
    let digest = Sha256::digest(&bytes);
    let manifest = format!(
        "name = \"probe\"\nversion = \"0.1.0\"\nprotocol = 1\nruntime = \"wasm\"\ncomponent = \"plugin.wasm\"\nsha256 = \"sha256:{digest:x}\"\ntimeout_ms = 5000\n{capabilities}"
    );
    fs::write(dir.join("plugin.toml"), manifest).unwrap();
    let host = ScriptedHost::builder(&dir)
        .responder(responder)
        .start()
        .unwrap();
    Fixture { host, root }
}

pub(super) fn jobs_responder() -> impl HostResponder {
    Script(|method: &str, _: &Value| match method {
        "process.open" | "process.open_background" => {
            Some(ScriptReply::Respond(Ok(json!({ "job": JOB }))))
        }
        "ui.message" => Some(ScriptReply::Respond(Ok(Value::Null))),
        _ => None,
    })
}

pub(super) fn state_value() -> Value {
    json!({
        "buffer": 1,
        "revision": 7,
        "path": "/tmp/scripted.rs",
        "language": "rust",
        "mode": "normal",
        "cursor": { "line": 0, "byte_column": 0 },
        "selection": null,
        "text": "hello\n",
    })
}

pub(super) fn invoke(
    host: &ScriptedHost,
    command: &str,
    args: Value,
) -> Result<Value, kawi_plugin::PluginError> {
    let request = host
        .start_invocation(command, args, InvocationContext::redacted())
        .unwrap();
    host.wait_for_finished(request, TIMEOUT).unwrap()
}

pub(super) fn started_job(host: &ScriptedHost) {
    assert_eq!(invoke(host, "start", json!([])).unwrap(), Value::Null);
}

pub(super) fn wait_ready(host: &ScriptedHost) {
    host.activate().unwrap();
    let deadline = Instant::now() + TIMEOUT;
    while host.status() != Some(PluginStatus::Ready) {
        assert!(Instant::now() < deadline, "plugin did not become ready");
        std::thread::sleep(Duration::from_millis(10));
    }
}
