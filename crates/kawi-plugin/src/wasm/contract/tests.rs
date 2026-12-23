use super::*;
use crate::error::PluginError;

fn error_message(imports: &[&str]) -> String {
    let imports = imports
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    match validate_contract_imports(&imports).expect_err("expected a contract mismatch") {
        PluginError::Initialize(message) => message,
        error => panic!("expected an initialization error, got {error:?}"),
    }
}

#[test]
fn accepts_imports_for_the_current_contract() {
    let imports = vec![
        format!("kawi:plugin/types@{WIT_VERSION}"),
        format!("kawi:plugin/editor-read@{WIT_VERSION}"),
        "wasi:cli/environment@0.2.12".to_owned(),
    ];
    assert!(validate_contract_imports(&imports).is_ok());
}

#[test]
fn rejects_an_older_contract_with_required_found_and_rebuild() {
    assert_eq!(
        error_message(&["kawi:plugin/types@0.13.0"]),
        format!(
            "component contract mismatch: required kawi:plugin@{WIT_VERSION}, found kawi:plugin@0.13.0; rebuild the plugin against kawi:plugin@{WIT_VERSION}"
        )
    );
}

#[test]
fn reports_each_mismatched_contract_once_in_version_order() {
    assert_eq!(
        error_message(&[
            "kawi:plugin/types@0.13.0",
            "kawi:plugin/editor-read@0.13.0",
            "kawi:plugin/types@0.12.0",
        ]),
        format!(
            "component contract mismatch: required kawi:plugin@{WIT_VERSION}, found kawi:plugin@0.12.0, kawi:plugin@0.13.0; rebuild the plugin against kawi:plugin@{WIT_VERSION}"
        )
    );
}

#[test]
fn rejects_an_unversioned_contract_import() {
    assert_eq!(
        error_message(&["kawi:plugin/types"]),
        format!(
            "component contract mismatch: required kawi:plugin@{WIT_VERSION}, found unversioned import kawi:plugin/types; rebuild the plugin against kawi:plugin@{WIT_VERSION}"
        )
    );
}

#[test]
fn reports_versioned_and_unversioned_contract_imports() {
    assert_eq!(
        error_message(&["kawi:plugin/types@0.13.0", "kawi:plugin/editor-read"]),
        format!(
            "component contract mismatch: required kawi:plugin@{WIT_VERSION}, found kawi:plugin@0.13.0, unversioned import kawi:plugin/editor-read; rebuild the plugin against kawi:plugin@{WIT_VERSION}"
        )
    );
}
