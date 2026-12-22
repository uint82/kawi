use kawi_lsp::{DiagnosticMode, DiagnosticOrigin, Languages, LspEvent, LspService};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod support;

use support::{
    escape_toml, temp_project, wait_for, wait_for_log_prefix, wait_for_ready, FAKE_SERVER,
};

fn dynamic_config(root: &Path, registrations: Value, unregistration: Option<Value>) -> PathBuf {
    let path = root.join("languages.toml");
    let command = escape_toml(FAKE_SERVER);
    let registrations = escape_toml(&registrations.to_string());
    let unregistration = unregistration.map_or_else(String::new, |value| {
        format!(
            "FAKE_LSP_DYNAMIC_UNREGISTRATION = \"{}\"\n",
            escape_toml(&value.to_string())
        )
    });
    let text = format!(
        "[server.fake]\ncommand = \"{command}\"\nargs = []\n\n[server.fake.env]\nFAKE_LSP_SYNC = \"full\"\nFAKE_LSP_DYNAMIC_REGISTRATIONS = \"{registrations}\"\n{unregistration}\n[[language]]\nname = \"rust\"\nlanguage_id = \"rust\"\nextensions = [\"rs\"]\nroot_markers = [\"Cargo.toml\"]\nservers = [\"fake\"]\n"
    );
    fs::write(&path, text).expect("config");
    path
}

fn start_dynamic(root: &Path, registrations: Value, unregistration: Option<Value>) -> LspService {
    let languages = Languages::load(&dynamic_config(root, registrations, unregistration));
    let (wake, _wake_rx) = mpsc::channel();
    LspService::with_initialize_timeout(languages, wake, Duration::from_secs(5)).expect("service")
}

fn pyright_registration(id: &str) -> Value {
    dynamic_registration(id, "pyright")
}

fn dynamic_registration(id: &str, identifier: &str) -> Value {
    json!({
        "id": id,
        "method": "textDocument/diagnostic",
        "registerOptions": {
            "documentSelector": null,
            "interFileDependencies": false,
            "workspaceDiagnostics": false,
            "identifier": identifier
        }
    })
}

#[test]
fn dynamic_registration_enables_pull_diagnostics_without_static_provider() {
    let root = temp_project("dynamic_pull");
    let service = start_dynamic(
        &root,
        json!({"registrations": [pyright_registration("pyright-registration")]}),
        None,
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);

    wait_for(
        &service,
        |event| matches!(event, LspEvent::DiagnosticMode(event) if event.mode == DiagnosticMode::Pull),
    );
    let event = wait_for(
        &service,
        |event| matches!(event, LspEvent::Diagnostics(event) if event.origin == DiagnosticOrigin::Pull),
    );
    let LspEvent::Diagnostics(event) = event else {
        unreachable!();
    };
    assert_eq!(event.identifier.as_deref(), Some("pyright"));
}

#[test]
fn duplicate_dynamic_identifiers_issue_one_pull_per_document() {
    let root = temp_project("dynamic_duplicate");
    let service = start_dynamic(
        &root,
        json!({"registrations": [
            pyright_registration("first"),
            pyright_registration("second")
        ]}),
        None,
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);

    let first = wait_for_log_prefix(&service, "diagnostic:1:none");
    let mut count = usize::from(matches!(first, LspEvent::Log { .. }));
    let deadline = Instant::now() + Duration::from_millis(250);
    while Instant::now() < deadline {
        while let Some(event) = service.try_recv() {
            if matches!(&event, LspEvent::Log { message, .. } if message == "diagnostic:1:none") {
                count += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(count, 1);
}

#[test]
fn unregistration_returns_server_to_push_diagnostics() {
    let root = temp_project("dynamic_unregister");
    let service = start_dynamic(
        &root,
        json!({"registrations": [pyright_registration("temporary")]}),
        Some(json!({"unregistrations": [{
            "id": "temporary",
            "method": "textDocument/diagnostic"
        }]})),
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);
    wait_for(
        &service,
        |event| matches!(event, LspEvent::DiagnosticMode(event) if event.mode == DiagnosticMode::Pull),
    );
    wait_for(
        &service,
        |event| matches!(event, LspEvent::DiagnosticMode(event) if event.mode == DiagnosticMode::Push),
    );
}

#[test]
fn malformed_diagnostic_registration_is_rejected_and_does_not_enable_pull() {
    let root = temp_project("dynamic_invalid");
    let service = start_dynamic(
        &root,
        json!({"registrations": [{
            "id": "broken",
            "method": "textDocument/diagnostic",
            "registerOptions": {"documentSelector": null}
        }]}),
        None,
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);
    wait_for_log_prefix(&service, "response:1007:error:");

    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline {
        while let Some(event) = service.try_recv() {
            assert!(
                !matches!(
                    event,
                    LspEvent::DiagnosticMode(ref event) if event.mode != DiagnosticMode::Push
                ),
                "invalid registration changed diagnostic mode: {event:?}"
            );
            assert!(
                !matches!(
                    event,
                    LspEvent::Diagnostics(ref event) if event.origin == DiagnosticOrigin::Pull
                ),
                "invalid registration enabled pull diagnostics"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn document_selector_requires_matching_language_scheme_and_pattern() {
    let root = temp_project("dynamic_selector");
    let service = start_dynamic(
        &root,
        json!({"registrations": [{
            "id": "scoped",
            "method": "textDocument/diagnostic",
            "registerOptions": {
                "documentSelector": [{
                    "language": "rust",
                    "scheme": "file",
                    "pattern": "**/*.rs"
                }],
                "interFileDependencies": false,
                "workspaceDiagnostics": false,
                "identifier": "scoped"
            }
        }]}),
        None,
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);
    let event = wait_for(
        &service,
        |event| matches!(event, LspEvent::Diagnostics(event) if event.origin == DiagnosticOrigin::Pull),
    );
    assert!(
        matches!(event, LspEvent::Diagnostics(ref event) if event.identifier.as_deref() == Some("scoped"))
    );
}

#[test]
fn non_matching_dynamic_selector_does_not_issue_pull_request() {
    let root = temp_project("dynamic_selector_miss");
    let service = start_dynamic(
        &root,
        json!({"registrations": [{
            "id": "python-only",
            "method": "textDocument/diagnostic",
            "registerOptions": {
                "documentSelector": [{"language": "python"}],
                "interFileDependencies": false,
                "workspaceDiagnostics": false,
                "identifier": "python"
            }
        }]}),
        None,
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);

    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline {
        while let Some(event) = service.try_recv() {
            assert!(
                !matches!(event, LspEvent::Log { ref message, .. } if message.starts_with("diagnostic:")),
                "unmatched selector issued pull request"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn partial_unregistration_keeps_the_remaining_pull_provider() {
    let root = temp_project("dynamic_partial_unregister");
    let service = start_dynamic(
        &root,
        json!({"registrations": [
            dynamic_registration("drop", "drop"),
            dynamic_registration("keep", "keep")
        ]}),
        Some(json!({"unregistrations": [{
            "id": "drop",
            "method": "textDocument/diagnostic"
        }]})),
    );
    let file = root.join("src/main.rs");
    fs::write(&file, "fn main() {}\n").expect("file");
    assert!(service.open(&file, "fn main() {}\n"));
    wait_for_ready(&service);
    wait_for_log_prefix(&service, "response:1008:null");

    let mut pulls = 0usize;
    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline {
        while let Some(event) = service.try_recv() {
            if matches!(event, LspEvent::Log { ref message, .. } if message == "diagnostic:1:none")
            {
                pulls += 1;
            }
            assert!(
                !matches!(event, LspEvent::DiagnosticMode(ref event) if event.mode != DiagnosticMode::Pull),
                "partial unregistration returned to push diagnostics"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pulls, 1);
}
