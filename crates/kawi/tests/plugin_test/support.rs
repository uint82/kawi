use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use serde_json::Value;
use sha2::{Digest, Sha256};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(1);
const MAX_CONCURRENT_RUNS: usize = 4;
static ACTIVE_RUNS: Mutex<usize> = Mutex::new(0);
static RUN_SLOT_AVAILABLE: Condvar = Condvar::new();

struct RunSlot;

impl Drop for RunSlot {
    fn drop(&mut self) {
        let mut active = ACTIVE_RUNS
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *active -= 1;
        RUN_SLOT_AVAILABLE.notify_one();
    }
}

fn acquire_run_slot() -> RunSlot {
    let mut active = ACTIVE_RUNS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    while *active >= MAX_CONCURRENT_RUNS {
        active = RUN_SLOT_AVAILABLE
            .wait(active)
            .unwrap_or_else(|error| error.into_inner());
    }
    *active += 1;
    RunSlot
}

pub const ORDERING_CAPABILITIES: &str = r#"
[capabilities]
"editor.read" = true
"editor.write" = true
"editor.schedule" = true
"ui.message" = true
"ui.prompt" = true
"ui.overlay" = true
"#;

pub const EVENTS_BODY: &str = r#"
timeout_ms = 5000
subscribes = ["buffer_changed"]

[capabilities]
"editor.read" = true
"ui.message" = true
"#;

pub const COMMANDS_BODY: &str = r#"
timeout_ms = 5000

[capabilities]
"editor.commands" = true
"editor.keymaps" = true
"ui.message" = true
"#;

pub const AUTOCMDS_BODY: &str = r#"
timeout_ms = 5000

[capabilities]
"editor.autocmds" = true
"editor.schedule" = true
"editor.variables" = true
"ui.message" = true
"#;

pub const JOBS_BODY: &str = r#"
timeout_ms = 5000

[capabilities]
"process.spawn" = { commands = ["sh", "cat", "sleep"] }
"ui.message" = true
"#;

pub const FUZZY_FINDER_BODY: &str = r#"
timeout_ms = 5000

[capabilities]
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

[[activation_events]]
event = "on_startup"
"#;

#[cfg(unix)]
const FAKE_CARGO: &str = r#"#!/bin/sh
set -eu
case "${1:-}" in
metadata)
  printf '{"target_directory":"%s","packages":[{"manifest_path":"%s/Cargo.toml","targets":[{"name":"probe","kind":["cdylib"],"crate_types":["cdylib"]}]}]}
' "$KAWI_FAKE_TARGET" "$KAWI_FAKE_ROOT"
  ;;
build)
  mkdir -p "$KAWI_FAKE_TARGET/wasm32-wasip2/release"
  cp "$KAWI_FAKE_WASM" "$KAWI_FAKE_TARGET/wasm32-wasip2/release/probe.wasm"
  ;;
*)
  echo "unexpected fake cargo arguments: $*" >&2
  exit 64
  ;;
esac
"#;

pub struct Project {
    root: PathBuf,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Project {
    pub fn new(label: &str) -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "kawi-plugin-test-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn install(&self, fixture: &str, body: &str) {
        self.install_path("probe", &fixtures_dir().join(fixture), body);
    }

    pub fn install_path(&self, name: &str, path: &Path, body: &str) {
        let bytes = fs::read(path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        fs::write(self.root.join("plugin.wasm"), &bytes).unwrap();
        let digest = Sha256::digest(&bytes);
        self.write_manifest(&standard_manifest(name, &format!("{digest:x}"), body));
    }

    pub fn install_example(&self, relative: &str) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(relative);
        self.install_path("fuzzy-finder", &path, FUZZY_FINDER_BODY);
    }

    pub fn copy_fixture(&self, fixture: &str) {
        let bytes = fs::read(fixtures_dir().join(fixture))
            .unwrap_or_else(|error| panic!("cannot read {fixture}: {error}"));
        fs::write(self.root.join("plugin.wasm"), bytes).unwrap();
    }

    pub fn write_manifest(&self, manifest: &str) {
        fs::write(self.root.join("plugin.toml"), manifest).unwrap();
    }

    pub fn write_case(&self, filename: &str, case: &Value) {
        self.write_raw_case(filename, &serde_json::to_string_pretty(case).unwrap());
    }

    pub fn write_raw_case(&self, filename: &str, text: &str) {
        let tests = self.root.join("tests");
        fs::create_dir_all(&tests).unwrap();
        fs::write(tests.join(filename), text).unwrap();
    }

    pub fn run_with_env(&self, args: &[&str], environment: &[(&str, &str)]) -> Output {
        let _slot = acquire_run_slot();
        let mut command = self.command();
        command.args(args);
        for (key, value) in environment {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    pub fn run_test(&self) -> Output {
        self.run_with_env(
            &["plugin", "test", self.root.to_str().unwrap(), "--no-build"],
            &[],
        )
    }

    #[cfg(unix)]
    pub fn run_test_built(&self, fixture: &str) -> Output {
        let bin = self.root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let cargo = bin.join("cargo");
        fs::write(&cargo, FAKE_CARGO).unwrap();
        let mut permissions = fs::metadata(&cargo).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        fs::set_permissions(&cargo, permissions).unwrap();
        fs::write(self.root.join("Cargo.toml"), "").unwrap();
        let root = self.root.canonicalize().unwrap();
        let target = root.join("target");
        let wasm = fixtures_dir().join(fixture);
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        self.run_with_env(
            &["plugin", "test", self.root.to_str().unwrap()],
            &[
                ("PATH", path.as_str()),
                ("KAWI_FAKE_ROOT", root.to_str().unwrap()),
                ("KAWI_FAKE_TARGET", target.to_str().unwrap()),
                ("KAWI_FAKE_WASM", wasm.to_str().unwrap()),
            ],
        )
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kawi"));
        command.current_dir(&self.root);
        command
    }
}

pub fn standard_manifest(name: &str, hash: &str, body: &str) -> String {
    format!(
        "name = \"{name}\"\nversion = \"0.1.0\"\nprotocol = 1\nruntime = \"wasm\"\ncomponent = \"plugin.wasm\"\nsha256 = \"sha256:{hash}\"\n{body}"
    )
}

pub fn assert_success(output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "expected success\n{}",
        output_text(&output)
    );
    stdout
}

pub fn assert_failure(output: Output) -> String {
    assert!(
        !output.status.success(),
        "expected failure\n{}",
        output_text(&output)
    );
    output_text(&output)
}

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kawi-plugin/tests/fixtures/wasm")
}

fn output_text(output: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
