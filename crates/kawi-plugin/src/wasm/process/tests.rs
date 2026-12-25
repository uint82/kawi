use std::collections::BTreeMap;

use super::*;
use crate::capability::{Capability, EffectiveCapabilities, Scope};
use crate::manifest::{PluginManifest, PluginRuntime};
use kawi_process::ProcessPool;

fn plugin() -> LoadedPlugin {
    LoadedPlugin {
        manifest: PluginManifest {
            name: "runner".to_string(),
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
        disabled_reason: None,
        data_dir: None,
    }
}

fn registry(granted: Option<Scope>) -> CapabilityRegistry {
    let registry = CapabilityRegistry::default();
    let granted = granted
        .map(|scope| BTreeMap::from([(Capability::ProcessSpawn, scope)]))
        .unwrap_or_default();
    registry.replace(BTreeMap::from([(
        "runner".to_string(),
        EffectiveCapabilities { granted },
    )]));
    registry
}

#[test]
fn runs_an_authorized_command() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/sh".to_string()]))),
        HostEnvironment::default(),
    );
    let output = runner
        .run(
            "/bin/sh",
            &["-c".to_string(), "printf hi".to_string()],
            1_000,
        )
        .unwrap();
    assert!(output.success);
    assert_eq!(output.stdout, "hi");
}

#[test]
fn rejects_a_command_outside_the_scope() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/true".to_string()]))),
        HostEnvironment::default(),
    );
    let error = runner
        .run("/bin/sh", &["-c".to_string(), "true".to_string()], 1_000)
        .unwrap_err();
    assert_eq!(error.code, crate::protocol::CAPABILITY_DENIED);
}

#[test]
fn rejects_an_ungranted_command_with_the_capability_error() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/true".to_string()]))),
        HostEnvironment::default(),
    );
    let error = runner.run("/bin/false", &[], 1_000).unwrap_err();
    assert_eq!(error.code, -32012);
}

#[test]
fn passes_arguments_without_a_shell() {
    let marker = std::env::temp_dir().join(format!("kawi-process-shell-{}", std::process::id()));
    let _ = std::fs::remove_file(&marker);
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/echo".to_string()]))),
        HostEnvironment::default(),
    );
    let argument = format!(";touch {}", marker.display());
    let output = runner
        .run("/bin/echo", std::slice::from_ref(&argument), 1_000)
        .unwrap();
    assert_eq!(output.stdout.trim(), argument);
    assert!(!marker.exists());
}

#[test]
fn caps_process_output() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec![
            "/bin/sh".to_string(),
            "yes".to_string(),
            "head".to_string(),
        ]))),
        HostEnvironment::default(),
    );
    let output = runner
        .run(
            "/bin/sh",
            &["-c".to_string(), "yes x | head -c 100000".to_string()],
            2_000,
        )
        .unwrap();
    assert!(output.success);
    assert_eq!(output.stdout.len(), MAX_OUTPUT_BYTES);
}

#[test]
fn terminates_a_process_that_exceeds_its_timeout() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/sh".to_string()]))),
        HostEnvironment::default(),
    );
    let started = Instant::now();
    let error = runner
        .run(
            "/bin/sh",
            &["-c".to_string(), "while :; do :; done".to_string()],
            100,
        )
        .unwrap_err();
    assert!(error.message.contains("timed out"));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn resolves_a_bare_grant_at_call_time() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["echo".to_string()]))),
        HostEnvironment::default(),
    );
    let output = runner.run("/bin/echo", &["ok".to_string()], 1_000).unwrap();
    assert_eq!(output.stdout.trim(), "ok");
}

#[test]
fn rejects_relative_commands_at_call_time() {
    let runner = ProcessRunner::new(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/sh".to_string()]))),
        HostEnvironment::default(),
    );
    let error = runner.run("./sh", &[], 1_000).unwrap_err();
    assert_eq!(error.code, crate::protocol::PLUGIN_UNAVAILABLE);
}

#[test]
fn refuses_to_spawn_when_the_pool_is_full() {
    let pool = ProcessPool::new(1);
    let _held = pool.acquire("runner").expect("held slot");
    let runner = ProcessRunner::with_pool(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/sh".to_string()]))),
        HostEnvironment::default(),
        pool,
        Cancellation::new(),
    );
    let marker =
        std::env::temp_dir().join(format!("kawi-process-pool-full-{}", std::process::id()));
    let command = format!("touch {}", marker.display());
    let error = runner
        .run("/bin/sh", &["-c".to_string(), command], 1_000)
        .unwrap_err();
    assert_eq!(error.code, crate::protocol::PLUGIN_UNAVAILABLE);
    assert!(error.message.contains("1 direct child"));
    assert!(!marker.exists());
}

#[test]
fn releases_the_slot_after_the_process_exits() {
    let pool = ProcessPool::new(1);
    let runner = ProcessRunner::with_pool(
        plugin(),
        registry(Some(Scope::Commands(vec!["/bin/sh".to_string()]))),
        HostEnvironment::default(),
        pool.clone(),
        Cancellation::new(),
    );
    runner
        .run("/bin/sh", &["-c".to_string(), "exit 0".to_string()], 1_000)
        .unwrap();
    assert!(pool.acquire("runner").is_some());
}

fn runner_with_commands(commands: &[&str], cancellation: Cancellation) -> ProcessRunner {
    ProcessRunner::with_pool(
        plugin(),
        registry(Some(Scope::Commands(
            commands
                .iter()
                .map(|command| (*command).to_string())
                .collect(),
        ))),
        HostEnvironment::default(),
        ProcessPool::new(crate::protocol::MAX_CHILD_PROCESSES_PER_PLUGIN),
        cancellation,
    )
}

fn marker_path(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("kawi-process-{label}-{}", std::process::id()))
}

fn wait_for_marker(path: &std::path::Path) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !path.exists() {
        assert!(Instant::now() < deadline, "process did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn kill_process_group(path: &std::path::Path) {
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(leader) = text.trim().parse() {
            kawi_process::signal_group(leader, kawi_process::ProcessSignal::Kill);
        }
    }
    let _ = std::fs::remove_file(path);
}

fn cancel_running_process(
    label: &str,
    request: impl FnOnce(&Cancellation),
) -> (Result<ProcessOutput, RpcError>, Duration) {
    let cancellation = Cancellation::new();
    let runner = runner_with_commands(&["/bin/sh", "/bin/sleep"], cancellation.clone());
    let marker = marker_path(label);
    let _ = std::fs::remove_file(&marker);
    let command = format!("echo ready > {}; exec /bin/sleep 30", marker.display());
    let worker =
        std::thread::spawn(move || runner.run("/bin/sh", &["-c".to_string(), command], 2_000));
    wait_for_marker(&marker);
    let started = Instant::now();
    request(&cancellation);
    let result = worker.join().unwrap();
    let elapsed = started.elapsed();
    let _ = std::fs::remove_file(&marker);
    (result, elapsed)
}

#[test]
fn restart_cancels_a_running_process() {
    let (result, elapsed) = cancel_running_process("restart", Cancellation::request_restart);
    let error = result.unwrap_err();
    assert_eq!(error.code, crate::protocol::PLUGIN_UNAVAILABLE);
    assert!(error.message.contains("restart"), "{}", error.message);
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

#[test]
fn shutdown_cancels_a_running_process() {
    let (result, elapsed) = cancel_running_process("shutdown", Cancellation::request_shutdown);
    let error = result.unwrap_err();
    assert_eq!(error.code, crate::protocol::PLUGIN_UNAVAILABLE);
    assert!(error.message.contains("shutting down"), "{}", error.message);
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

#[test]
fn does_not_spawn_after_cancellation() {
    let cancellation = Cancellation::new();
    cancellation.request_shutdown();
    let runner = runner_with_commands(&["/bin/sh"], cancellation);
    let marker = marker_path("pre-cancelled");
    let _ = std::fs::remove_file(&marker);
    let command = format!("echo ran > {}", marker.display());
    let error = runner
        .run("/bin/sh", &["-c".to_string(), command], 1_000)
        .unwrap_err();
    assert!(error.message.contains("shutting down"), "{}", error.message);
    assert!(!marker.exists());
}

#[test]
fn returns_when_a_descendant_keeps_the_output_pipes_open() {
    let marker = marker_path("descendant");
    let _ = std::fs::remove_file(&marker);
    let runner = runner_with_commands(&["/bin/sh", "sleep"], Cancellation::new());
    let command = format!(
        "echo $$ > {}; printf hi; sleep 3 & exit 0",
        marker.display()
    );
    let started = Instant::now();
    let output = runner
        .run("/bin/sh", &["-c".to_string(), command], 10_000)
        .unwrap();
    let elapsed = started.elapsed();
    kill_process_group(&marker);
    assert!(output.success);
    assert_eq!(output.stdout, "hi");
    assert_eq!(output.stderr, "");
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[test]
fn bounds_output_reads_when_a_descendant_keeps_writing() {
    let marker = marker_path("output-flood");
    let _ = std::fs::remove_file(&marker);
    let runner = runner_with_commands(&["/bin/sh"], Cancellation::new());
    let command = format!(
        "echo $$ > {}; while :; do echo x; done & exit 0",
        marker.display()
    );
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let result = runner.run("/bin/sh", &["-c".to_string(), command], 10_000);
        let _ = done_tx.send(result);
    });
    wait_for_marker(&marker);
    let result = done_rx.recv_timeout(Duration::from_secs(2));
    kill_process_group(&marker);
    let output = result
        .expect("descendant output kept process.run blocked")
        .unwrap();
    worker.join().unwrap();
    assert!(output.success);
    assert!(output.stdout.len() <= MAX_OUTPUT_BYTES);
}
