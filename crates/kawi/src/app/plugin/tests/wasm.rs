use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use kawi_plugin::PluginStatus;

use super::common::*;

#[test]
fn inspect_reports_a_wasm_manifest_and_hash() {
    let root = temp_dir("inspect-wasm");
    let hash = write_plugin(&root, None);
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    #[cfg(feature = "wasm")]
    assert!(matches!(
        app.plugins.status("wasm"),
        Some(PluginStatus::Stopped | PluginStatus::Starting | PluginStatus::Error(_))
    ));
    #[cfg(not(feature = "wasm"))]
    assert_eq!(app.plugins.status("wasm"), Some(PluginStatus::Disabled));
    app.handle_plugin_command("inspect wasm");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines.iter().any(|line| line == "runtime: wasm"));
    assert!(lines.iter().any(|line| line == "component: plugin.wasm"));
    assert!(lines
        .iter()
        .any(|line| line.contains(&format!("sha256: sha256:{hash}"))));
    assert!(lines
        .iter()
        .any(|line| line.contains("declares: editor.read")));
    #[cfg(feature = "wasm")]
    assert!(lines.iter().any(|line| line == "imports:"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lists_wasm_plugins_with_the_wasm_runtime_label() {
    let root = temp_dir("list-wasm");
    write_plugin(&root, None);
    let mut app = app();
    load_plugins(&mut app, &root);
    app.handle_plugin_command("list");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines
        .iter()
        .any(|line| line.contains("wasm") && line.contains(" wasm ")));
    assert!(!lines
        .iter()
        .any(|line| line.contains("trusted compatibility runtime")));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "wasm")]
#[test]
fn wasm_network_capability_is_labeled_enforced() {
    let root = temp_dir("wasm-net-label");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kawi-plugin/tests/fixtures/wasm/editor-read.wasm");
    let bytes = fs::read(fixture).unwrap();
    write_plugin_manifest_with(
        &root,
        &bytes,
        None,
        &[],
        "\"net.connect\" = { hosts = [\"127.0.0.1:443\"] }\n",
    );
    let mut app = app();
    load_plugins(&mut app, &root);
    let lines = app.plugins.capability_lines("wasm");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("net.connect (enforced)")),
        "{lines:?}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "wasm")]
#[test]
fn wasm_resolution_warning_is_listed_without_counting_as_failure() {
    let root = temp_dir("wasm-resolution-warning");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kawi-plugin/tests/fixtures/wasm/editor-host.wasm");
    let bytes = fs::read(fixture).unwrap();
    write_plugin_manifest_with(
        &root,
        &bytes,
        None,
        &["editor.read"],
        "\"net.connect\" = { hosts = [\"kawi-resolution.invalid:443\"] }\n",
    );
    let mut app = app();
    load_plugins(&mut app, &root);
    app.plugins.restart(Some("wasm")).unwrap();
    wait_until_ready(&mut app);
    wait_for_network_warning(&mut app);
    app.handle_plugin_command("list");
    let lines = app.pager.as_ref().expect("pager");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("network warning: kawi-resolution.invalid")),
        "{lines:?}"
    );
    assert!(app
        .plugins
        .logs("wasm")
        .iter()
        .any(|line| line.contains("network warning: kawi-resolution.invalid")));
    for _ in 0..6 {
        app.plugins.restart(Some("wasm")).unwrap();
        wait_until_ready(&mut app);
        assert_eq!(app.plugins.status("wasm"), Some(PluginStatus::Ready));
    }
    app.poll_plugins();
    assert_eq!(
        app.plugins
            .capability_lines("wasm")
            .iter()
            .filter(|line| line.contains("network warning:"))
            .count(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "wasm")]
fn wait_for_network_warning(app: &mut crate::app::App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !app
        .plugins
        .logs("wasm")
        .iter()
        .any(|line| line.contains("network warning: kawi-resolution.invalid"))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "network warning did not arrive: {:?}",
            app.plugins.logs("wasm")
        );
        app.poll_plugins();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(feature = "wasm")]
fn wait_until_ready(app: &mut crate::app::App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.plugins.status("wasm") != Some(PluginStatus::Ready) {
        assert!(
            std::time::Instant::now() < deadline,
            "plugin did not become ready: {:?} {:?}",
            app.plugins.status("wasm"),
            app.plugins.logs("wasm")
        );
        app.poll_plugins();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn inspect_reports_the_computed_hash_when_the_manifest_lies() {
    let root = temp_dir("inspect-wasm-mismatch");
    let hash = write_plugin(&root, Some(&"0".repeat(64)));
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("hash mismatch")));
    assert_eq!(app.plugins.status("wasm"), Some(PluginStatus::Disabled));
    app.handle_plugin_command("inspect wasm");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines
        .iter()
        .any(|line| line.contains(&format!("sha256: sha256:{hash}"))));
    assert!(lines
        .iter()
        .any(|line| line.contains(&format!("declared sha256: sha256:{}", "0".repeat(64)))));
    assert!(lines.iter().any(|line| line.contains("disabled:")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn malformed_wasm_is_reported_as_disabled() {
    let root = temp_dir("inspect-wasm-malformed");
    write_plugin_bytes(&root, b"not a component", None);
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("not a WebAssembly component")));
    assert_eq!(app.plugins.status("wasm"), Some(PluginStatus::Disabled));
    app.handle_plugin_command("inspect wasm");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines.iter().any(|line| line.contains("disabled:")));
    fs::remove_dir_all(root).unwrap();
}

fn write_plugin(root: &Path, declared: Option<&str>) -> String {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kawi-plugin/tests/fixtures/wasm/editor-read.wasm");
    let bytes = fs::read(fixture).unwrap();
    write_plugin_bytes(root, &bytes, declared)
}

fn write_plugin_bytes(root: &Path, bytes: &[u8], declared: Option<&str>) -> String {
    write_plugin_manifest(root, bytes, declared, "")
}

fn write_plugin_manifest(root: &Path, bytes: &[u8], declared: Option<&str>, extra: &str) -> String {
    write_plugin_manifest_with(root, bytes, declared, &["editor.read"], extra)
}

fn write_plugin_manifest_with(
    root: &Path,
    bytes: &[u8],
    declared: Option<&str>,
    capabilities: &[&str],
    extra: &str,
) -> String {
    let dir = root.join("wasm");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let declared = declared.unwrap_or(&hash);
    let capabilities = capabilities
        .iter()
        .map(|capability| format!("\"{capability}\" = true\n"))
        .collect::<String>();
    fs::write(
        dir.join("plugin.toml"),
        format!(
            "name = \"wasm\"\nversion = \"0.1.0\"\nprotocol = 1\nruntime = \"wasm\"\ncomponent = \"plugin.wasm\"\nsha256 = \"{declared}\"\n\n[capabilities]\n{capabilities}{extra}"
        ),
    )
    .unwrap();
    hash
}

#[cfg(feature = "wasm")]
#[cfg(feature = "wasm")]
#[test]
fn inspect_detects_a_component_replaced_after_load() {
    let root = temp_dir("inspect-wasm-replaced");
    write_plugin(&root, None);
    let mut app = app();
    load_plugins(&mut app, &root);
    fs::write(root.join("wasm/plugin.wasm"), b"replaced").unwrap();
    app.handle_plugin_command("inspect wasm");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines.iter().any(|line| line.contains("changed since load")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn no_plugins_skips_loading_and_wasm_compilation() {
    let root = super::common::temp_dir("no_plugins");
    let dir = root.join("wasm");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.toml"),
        r#"name = "wasm"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("plugin.wasm"), b"not a component").unwrap();
    let mut app = super::common::app();
    let lock = kawi_plugin::PluginLock::default();
    let warnings = app.plugins.load(
        crate::app::plugin::PluginLoadContext {
            installed: &root.join("installed"),
            dev: &root,
            managed_data: &root.join("plugin-data"),
            dev_data: &root.join("plugin-data-dev"),
            lock: &lock,
            workspace: &root,
            settings: &root.join("plugins.toml"),
            commands: &mut app.commands,
            keymaps: &mut app.keymaps,
            leaders: &app.leaders,
            wake: app.events.wake(),
        },
        false,
    );
    assert!(warnings.is_empty());
    assert!(app.plugins.plugins().is_empty());
    assert_eq!(app.plugins.target(0), None);
    std::fs::remove_dir_all(root).unwrap();
}
