use kawi_lsp::{DiagnosticOrigin, Languages, LspEvent, LspService};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod support;

use support::{
    escape_toml, temp_project, wait_for, wait_for_log_prefix, wait_for_ready, FAKE_SERVER,
};

fn pull_config(root: &Path) -> PathBuf {
    let path = root.join("languages.toml");
    let command = escape_toml(FAKE_SERVER);
    let text = format!(
        "[server.fake]\ncommand = \"{command}\"\nargs = []\n\n[server.fake.env]\nFAKE_LSP_SYNC = \"full\"\nFAKE_LSP_PULL_DIAGNOSTICS = \"1\"\nFAKE_LSP_PULL_IDENTIFIER = \"fake-pull\"\n\n[[language]]\nname = \"rust\"\nlanguage_id = \"rust\"\nextensions = [\"rs\"]\nroot_markers = [\"Cargo.toml\"]\nservers = [\"fake\"]\n"
    );
    fs::write(&path, text).expect("config");
    path
}

fn start_pull(root: &Path) -> LspService {
    let languages = Languages::load(&pull_config(root));
    let (wake, _wake_rx) = mpsc::channel();
    LspService::with_initialize_timeout(languages, wake, Duration::from_secs(5)).expect("service")
}

fn wait_for_pull(service: &LspService, version: i32) -> LspEvent {
    wait_for(service, |event| {
        matches!(
            event,
            LspEvent::Diagnostics(diagnostics)
                if diagnostics.origin == DiagnosticOrigin::Pull
                    && diagnostics.version == Some(version)
                    && diagnostics.diagnostics[0].message == format!("pull:{version}")
        )
    })
}

fn assert_no_pull_request(service: &LspService, wait: Duration) {
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        while let Some(event) = service.try_recv() {
            assert!(
                !matches!(&event, LspEvent::Log { message, .. } if message.starts_with("diagnostic:")),
                "unexpected pull request: {event:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_and_wait(service: &LspService, file: &Path) {
    assert!(service.open(file, "a\n"));
    wait_for_ready(service);
    wait_for_pull(service, 1);
}

#[test]
fn paused_changes_pull_once_at_the_latest_version_after_resume() {
    let root = temp_project("paused_changes");
    let service = start_pull(&root);
    let file = root.join("src/main.rs");
    open_and_wait(&service, &file);
    assert!(service.set_document_diagnostics_paused(true));
    assert!(service.change(&file, "ab\n"));
    wait_for_log_prefix(&service, "change:2:full:ab");
    assert!(service.change(&file, "abc\n"));
    wait_for_log_prefix(&service, "change:3:full:abc");
    assert_no_pull_request(&service, Duration::from_millis(300));
    assert!(service.set_document_diagnostics_paused(false));
    wait_for_log_prefix(&service, "diagnostic:3:pull:1");
    wait_for_pull(&service, 3);
    assert_no_pull_request(&service, Duration::from_millis(80));
}

#[test]
fn pausing_moves_a_scheduled_pull_to_resume() {
    let root = temp_project("pausing_scheduled");
    let service = start_pull(&root);
    let file = root.join("src/main.rs");
    open_and_wait(&service, &file);
    assert!(service.change(&file, "ab\n"));
    assert!(service.set_document_diagnostics_paused(true));
    wait_for_log_prefix(&service, "change:2:full:ab");
    assert_no_pull_request(&service, Duration::from_millis(300));
    assert!(service.set_document_diagnostics_paused(false));
    wait_for_log_prefix(&service, "diagnostic:2:pull:1");
    wait_for_pull(&service, 2);
}

#[test]
fn closing_a_paused_document_drops_its_deferred_pull() {
    let root = temp_project("paused_close");
    let service = start_pull(&root);
    let file = root.join("src/main.rs");
    open_and_wait(&service, &file);
    assert!(service.set_document_diagnostics_paused(true));
    assert!(service.change(&file, "ab\n"));
    wait_for_log_prefix(&service, "change:2:full:ab");
    assert!(service.close(&file));
    wait_for_log_prefix(&service, "close");
    assert!(service.set_document_diagnostics_paused(false));
    assert_no_pull_request(&service, Duration::from_millis(300));
}

#[test]
fn resuming_without_pending_changes_does_not_pull() {
    let root = temp_project("paused_idle");
    let service = start_pull(&root);
    let file = root.join("src/main.rs");
    open_and_wait(&service, &file);
    assert!(service.set_document_diagnostics_paused(true));
    assert!(service.set_document_diagnostics_paused(false));
    assert_no_pull_request(&service, Duration::from_millis(250));
}
