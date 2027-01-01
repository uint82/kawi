use std::path::PathBuf;
use std::sync::{Arc, Barrier};

use wasmtime::component::Component;

use super::*;
use crate::wasm::cache;
use crate::wasm::policy::WIT_VERSION;

mod limits;

#[test]
fn hashes_component_bytes() {
    assert_eq!(
        digest(b"plugin"),
        "sha256:5e689e2b01672bf33996e75d5e372ff60c536ce1599a1458e867cd8f4bef5160"
    );
}

#[test]
fn runtime_configures_the_engine() {
    assert!(WasmRuntime::new().is_ok());
}
#[test]
fn reuses_cached_components_by_hash() {
    let runtime = WasmRuntime::new().unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let (first, hash, _) = runtime.compile(&bytes, None).unwrap();
    let (second, second_hash, _) = runtime.compile(&bytes, None).unwrap();
    assert_eq!(hash, second_hash);
    assert!(std::sync::Arc::ptr_eq(&first, &second));
}

#[test]
fn shares_concurrent_compiles_by_hash() {
    const THREADS: usize = 8;
    let bytes = Arc::new(std::fs::read(fixture("network.wasm")).unwrap());
    let barrier = Arc::new(Barrier::new(THREADS));
    let runtimes = (0..THREADS)
        .map(|_| WasmRuntime::with_cache_dir(None).unwrap())
        .collect::<Vec<_>>();
    let handles = runtimes
        .into_iter()
        .map(|runtime| {
            let bytes = Arc::clone(&bytes);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                runtime.compile(&bytes, None).unwrap().0
            })
        })
        .collect::<Vec<_>>();
    let components = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    assert!(components
        .iter()
        .all(|component| Arc::ptr_eq(&components[0], component)));
}

#[test]
fn evicts_the_oldest_cached_component() {
    let runtime = WasmRuntime::new().unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let (component, _, _) = runtime.compile(&bytes, None).unwrap();
    let mut cache = ComponentCache::new(1);
    cache.insert("first".to_string(), std::sync::Arc::clone(&component));
    cache.insert("second".to_string(), std::sync::Arc::clone(&component));
    assert!(cache.get("first").is_none());
    assert!(cache.get("second").is_some());
}

#[test]
fn inspects_component_imports_and_hash() {
    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime
        .inspect(
            &fixture("editor-read.wasm"),
            None,
            &[Capability::EditorRead],
        )
        .unwrap();
    assert_eq!(
        inspection.imports,
        vec!["kawi:plugin/editor-read@0.16.0".to_string()]
    );
    assert_eq!(inspection.requested, vec![Capability::EditorRead]);
    assert!(inspection.hash.starts_with("sha256:"));
}

#[test]
fn inspects_renamed_imports_by_their_implements_name() {
    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime
        .inspect(
            &fixture("renamed-import.wasm"),
            None,
            &[Capability::EditorRead],
        )
        .unwrap();
    assert_eq!(
        inspection.imports,
        vec!["kawi:plugin/editor-read@0.16.0".to_string()]
    );
}

#[test]
fn rejects_nested_imports_without_a_matching_capability() {
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime
        .inspect(&fixture("nested-import.wasm"), None, &[])
        .unwrap_err();
    assert!(error.to_string().contains("alias/editor-read"));
    assert!(error.to_string().contains("[capabilities]"));
}

#[test]
fn accepts_components_with_no_imports() {
    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime.inspect(&fixture("empty.wasm"), None, &[]).unwrap();
    assert!(inspection.imports.is_empty());
    assert!(inspection.requested.is_empty());
}

#[test]
fn rejects_a_component_that_changed_after_load() {
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime
        .inspect(
            &fixture("editor-read.wasm"),
            Some("sha256:0000"),
            &[Capability::EditorRead],
        )
        .unwrap_err();
    assert!(error.to_string().contains("changed since load"));
    assert!(error.to_string().contains("run kawi plugin build"));
}

#[test]
fn rejects_malformed_components_without_panicking() {
    let runtime = WasmRuntime::new().unwrap();
    let path = std::env::temp_dir().join(format!("kawi-malformed-{}", std::process::id()));
    std::fs::write(&path, b"not a component").unwrap();
    let error = runtime.inspect(&path, None, &[]).unwrap_err();
    assert!(error.to_string().contains("invalid component"));
    assert!(error.to_string().contains("kawi plugin build"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn accepts_versioned_wasi_imports_with_a_grant() {
    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime
        .inspect(
            &fixture("editor-and-fs.wasm"),
            None,
            &[
                Capability::EditorRead,
                Capability::FsRead,
                Capability::FsWrite,
            ],
        )
        .unwrap();
    assert!(inspection
        .imports
        .contains(&"wasi:filesystem/types@0.2.12".to_string()));
}

#[test]
fn accepts_read_only_filesystem_imports() {
    use std::collections::BTreeSet;

    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime
        .inspect(
            &fixture("editor-and-fs.wasm"),
            None,
            &[Capability::EditorRead, Capability::FsRead],
        )
        .unwrap();
    assert_eq!(
        inspection.requested.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([Capability::EditorRead, Capability::FsRead])
    );
}

#[test]
fn rejects_component_imports_without_a_request() {
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime
        .inspect(
            &fixture("editor-and-fs.wasm"),
            None,
            &[Capability::EditorRead],
        )
        .unwrap_err();
    assert!(error.to_string().contains("wasi:filesystem/types@0.2.12"));
}

struct EchoState {
    wasi: wasmtime_wasi::WasiCtx,
    table: wasmtime::component::ResourceTable,
}

impl wasmtime_wasi::WasiView for EchoState {
    fn ctx(&mut self) -> wasmtime_wasi::WasiCtxView<'_> {
        wasmtime_wasi::WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl super::super::bindings::kawi::plugin::types::Host for EchoState {}

fn echo_linker(runtime: &WasmRuntime) -> wasmtime::component::Linker<EchoState> {
    let mut linker = wasmtime::component::Linker::new(runtime.engine());
    super::super::bindings::kawi::plugin::types::add_to_linker::<
        EchoState,
        wasmtime::component::HasSelf<EchoState>,
    >(&mut linker, |state| state)
    .unwrap();
    linker
}

fn echo_store(runtime: &WasmRuntime) -> wasmtime::Store<EchoState> {
    let state = EchoState {
        wasi: crate::wasm::WasiConfig::new().build(),
        table: wasmtime::component::ResourceTable::new(),
    };
    let mut store = wasmtime::Store::new(runtime.engine(), state);
    store.set_epoch_deadline(100);
    store
}

type EchoInstance = super::super::bindings::Host_;

fn block_on_call<F: std::future::Future>(future: F) -> F::Output {
    let deadline = crate::wasm::bridge::CallDeadline::new(std::time::Duration::from_secs(10));
    let wait = crate::wasm::wait::InvocationWait::default();
    crate::wasm::async_streams::block_on(future, &deadline, &wait)
}

fn start_echo(
    runtime: &WasmRuntime,
    store: &mut wasmtime::Store<EchoState>,
    component: &Component,
) -> EchoInstance {
    let linker = echo_linker(runtime);
    block_on_call(super::super::bindings::Host_::instantiate_async(
        store, component, &linker,
    ))
    .unwrap()
}

fn invoke_echo_ping(runtime: &WasmRuntime, component: &Component) -> String {
    let mut store = echo_store(runtime);
    let instance = start_echo(runtime, &mut store, component);
    let init = block_on_call(store.run_concurrent(async |accessor| {
        instance
            .kawi_plugin_lifecycle()
            .call_init(accessor, 1)
            .await
    }))
    .unwrap()
    .unwrap();
    assert!(init.is_ok());
    let result = block_on_call(store.run_concurrent(async |accessor| {
        instance
            .kawi_plugin_lifecycle()
            .call_invoke_command(accessor, "ping".to_string(), Vec::new())
            .await
    }))
    .unwrap()
    .unwrap()
    .unwrap();
    let super::super::bindings::kawi::plugin::types::Argument::Text(value) = result else {
        panic!("unexpected ping result");
    };
    value
}

#[test]
fn instantiates_and_calls_a_component() {
    let runtime = WasmRuntime::new().unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let (component, _, _) = runtime.compile(&bytes, None).unwrap();
    assert_eq!(invoke_echo_ping(&runtime, &component), "pong");
}

#[test]
fn loads_components_from_the_disk_cache() {
    let dir = temp_dir("disk_hit");
    let runtime = WasmRuntime::with_cache_dir(Some(dir.clone())).unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let hash = digest(&bytes);
    let component = Component::from_binary(runtime.engine(), &bytes).unwrap();
    cache::store(&dir, &hash, &component).unwrap();
    let (loaded, warning) = runtime.load_or_compile(&hash, &bytes).unwrap();
    assert!(warning.is_none());
    assert!(loaded
        .component_type()
        .imports(runtime.engine())
        .next()
        .is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recompiles_and_invokes_after_cache_tampering() {
    let dir = temp_dir("tamper_recovery");
    let runtime = WasmRuntime::with_cache_dir(Some(dir.clone())).unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let hash = digest(&bytes);
    let empty = std::fs::read(fixture("empty.wasm")).unwrap();
    let empty = Component::from_binary(runtime.engine(), &empty).unwrap();
    let path = cache::component_path(&dir, &hash);
    std::fs::write(path, empty.serialize().unwrap()).unwrap();
    let (component, warning) = runtime.load_or_compile(&hash, &bytes).unwrap();
    assert!(warning.is_none());
    assert_eq!(invoke_echo_ping(&runtime, &component), "pong");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reports_cache_store_failures() {
    let dir = temp_dir("disk_failure");
    let path = dir.join("not_a_directory");
    std::fs::write(&path, b"file").unwrap();
    let runtime = WasmRuntime::with_cache_dir(Some(path)).unwrap();
    let bytes = std::fs::read(fixture("echo.wasm")).unwrap();
    let (_, warning) = runtime.load_or_compile(&digest(&bytes), &bytes).unwrap();
    assert!(warning.is_some_and(|warning| warning.contains("wasm cache")));
    std::fs::remove_dir_all(dir).unwrap();
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "kawi_component_cache_{}_{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/wasm")
        .join(name)
}

#[test]
fn accepts_structural_type_imports() {
    let runtime = WasmRuntime::new().unwrap();
    let inspection = runtime.inspect(&fixture("echo.wasm"), None, &[]).unwrap();
    assert_eq!(
        inspection.imports,
        vec!["kawi:plugin/types@0.16.0".to_string()]
    );
}

// Pinned from kawi-plugin-sdk v0.13.0. Rebuilding it would make this test a very confident no-op.
#[test]
fn rejects_a_component_built_for_an_older_contract() {
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime
        .inspect(&fixture("echo-0.13.0.wasm"), None, &[])
        .unwrap_err();
    assert_eq!(error, contract_error("kawi:plugin@0.13.0"));
}

#[test]
fn rejects_a_component_with_an_unversioned_contract_import() {
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime
        .inspect(&fixture("unversioned-import.wasm"), None, &[])
        .unwrap_err();
    assert_eq!(
        error,
        contract_error("unversioned import kawi:plugin/types")
    );
}

fn contract_error(found: &str) -> PluginError {
    let required = format!("kawi:plugin@{WIT_VERSION}");
    PluginError::Initialize(format!(
        "component contract mismatch: required {required}, found {found}; rebuild the plugin against {required}"
    ))
}
