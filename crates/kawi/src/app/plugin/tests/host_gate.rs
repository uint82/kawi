use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kawi_buffer::Buffer;
use kawi_plugin::{Capability, EffectiveCapabilities, Scope};
use sha2::{Digest, Sha256};

use super::common::{
    load_plugins, start_plugin_command, temp_dir, wait_until_ready, PLUGIN_INVOCATION_TIMEOUT,
};
use crate::app::App;
use crate::keymap::Flavor;

const PLUGIN: &str = "trim";
const INITIAL_TEXT: &str = "alpha  \nbeta\t\n";
const TRIMMED_TEXT: &str = "alpha\nbeta\n";
const GRANTS: [Capability; 3] = [
    Capability::EditorRead,
    Capability::EditorWrite,
    Capability::UiMessage,
];

fn write_plugin(root: &Path) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/wasm-trim/trim.wasm");
    let bytes = fs::read(fixture).expect("trim fixture");
    let dir = root.join(PLUGIN);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), &bytes).unwrap();
    fs::write(
        dir.join("plugin.toml"),
        format!(
            r#"name = "{PLUGIN}"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "sha256:{:x}"
timeout_ms = 5000

[capabilities]
"editor.read" = true
"editor.write" = true
"ui.message" = true

[[commands]]
id = "trim"
title = "Trim trailing whitespace"
"#,
            Sha256::digest(&bytes)
        ),
    )
    .unwrap();
}

fn trim_app(root: &Path) -> App {
    write_plugin(root);
    let mut app = App::new(Buffer::from_string(INITIAL_TEXT), Flavor::Vim);
    let warnings = load_plugins(&mut app, root);
    assert!(warnings.is_empty(), "{warnings:?}");
    // Startup must finish with the grant in place; revoking earlier fails
    // component activation before the outer host gate runs.
    app.plugins.restart(Some(PLUGIN)).unwrap();
    wait_until_ready(&mut app, PLUGIN);
    app
}

fn set_grants(app: &mut App, capabilities: &[Capability]) {
    let granted = capabilities
        .iter()
        .map(|capability| (*capability, Scope::Unscoped))
        .collect::<BTreeMap<_, _>>();
    app.plugins.capabilities.replace(BTreeMap::from([(
        PLUGIN.to_string(),
        EffectiveCapabilities { granted },
    )]));
}

fn run_trim(app: &mut App) {
    start_plugin_command(app, &format!("{PLUGIN}.trim"), None);
    let deadline = Instant::now() + PLUGIN_INVOCATION_TIMEOUT;
    while app.plugins.in_flight.contains(PLUGIN) {
        assert!(Instant::now() < deadline, "trim did not finish");
        app.poll_plugins();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn denied_editor_apply_edit_leaves_the_buffer_unchanged() {
    let root = temp_dir("host-gate-apply-edit-denied");
    let mut app = trim_app(&root);
    let revision = app.editor.buffer_revision();
    set_grants(&mut app, &[Capability::EditorRead, Capability::UiMessage]);

    run_trim(&mut app);

    let message = app.message.clone().expect("denial message");
    assert!(
        message.contains("capability denied: editor.write"),
        "{message}"
    );
    assert_eq!(app.editor.text_lines(), vec!["alpha  ", "beta\t"]);
    assert_eq!(app.editor.buffer_revision(), revision);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn editor_apply_edit_succeeds_after_a_denied_attempt() {
    let root = temp_dir("host-gate-apply-edit-recovery");
    let mut app = trim_app(&root);
    set_grants(&mut app, &[Capability::EditorRead, Capability::UiMessage]);
    run_trim(&mut app);
    assert_eq!(app.editor.text_lines(), vec!["alpha  ", "beta\t"]);
    let denied_revision = app.editor.buffer_revision();
    set_grants(&mut app, &GRANTS);

    run_trim(&mut app);

    assert_eq!(app.editor.document_snapshot().to_string(), TRIMMED_TEXT);
    assert!(app.editor.buffer_revision() > denied_revision);
    fs::remove_dir_all(root).unwrap();
}
