use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::imports::validate_imports;
use crate::metadata::{
    ContractMetadata, EntryMetadata, ImportMetadata, PackageMetadata, RpcSpec, Stability,
};

fn wit_contract() -> WitContract {
    WitContract {
        package_id: "kawi:plugin@0.14.0".to_owned(),
        interface_ids: BTreeMap::from([(
            "types".to_owned(),
            "kawi:plugin/types@0.14.0".to_owned(),
        )]),
        importable_interfaces: BTreeSet::from(["types".to_owned()]),
        host_functions: BTreeSet::from(["types.run".to_owned()]),
        event_cases: BTreeSet::from(["types.event.done".to_owned()]),
    }
}

fn rpc_entry(rpc: &str, since: u64) -> EntryMetadata {
    EntryMetadata {
        rpc: RpcSpec::Name(rpc.to_owned()),
        since: Some(since),
        stability: Some(Stability::Stable),
        deprecated_since: None,
        replacement: None,
        capability: Some("editor.read".to_owned()),
        interactive: false,
        mutates: false,
    }
}

fn direct_entry() -> EntryMetadata {
    EntryMetadata {
        rpc: RpcSpec::Disabled(false),
        since: None,
        stability: None,
        deprecated_since: None,
        replacement: None,
        capability: None,
        interactive: false,
        mutates: false,
    }
}

fn metadata_contract() -> ContractMetadata {
    ContractMetadata {
        imports: vec![ImportMetadata {
            interface: Some("types".to_owned()),
            prefix: None,
            capabilities: vec![],
        }],
        package: PackageMetadata {
            id: "kawi:plugin@0.14.0".to_owned(),
            protocol_minor: 19,
        },
        methods: BTreeMap::from([("types.run".to_owned(), rpc_entry("run", 0))]),
        events: BTreeMap::from([("types.event.done".to_owned(), rpc_entry("done", 1))]),
    }
}

#[test]
fn validates_matching_contract() {
    let contract = validate(&wit_contract(), metadata_contract()).expect("valid contract");
    assert_eq!(contract.contract_version, "0.14.0");
    assert_eq!(contract.protocol_minor, 19);
    assert_eq!(contract.methods.len(), 1);
    assert_eq!(contract.events.len(), 1);
    assert_eq!(contract.imports[0].prefix, "kawi:plugin/types@0.14.0");
}

#[test]
fn rejects_unversioned_wit_package() {
    let mut wit = wit_contract();
    wit.package_id = "kawi:plugin".to_owned();
    let mut metadata = metadata_contract();
    metadata.package.id = "kawi:plugin".to_owned();
    let error = validate(&wit, metadata).expect_err("unversioned package");
    assert!(error.to_string().contains("has no version"), "{error}");
}

#[test]
fn rejects_missing_wit_method() {
    let mut metadata = metadata_contract();
    metadata.methods.clear();
    let error = validate(&wit_contract(), metadata).expect_err("missing method");
    assert!(error.to_string().contains("missing [types.run]"), "{error}");
}

#[test]
fn rejects_extra_event() {
    let mut metadata = metadata_contract();
    metadata
        .events
        .insert("types.event.extra".to_owned(), rpc_entry("extra", 1));
    let error = validate(&wit_contract(), metadata).expect_err("extra event");
    assert!(
        error.to_string().contains("extra [types.event.extra]"),
        "{error}"
    );
}

#[test]
fn rejects_duplicate_rpc_names() {
    let mut metadata = metadata_contract();
    metadata
        .events
        .insert("types.event.other".to_owned(), rpc_entry("done", 1));
    let mut wit = wit_contract();
    wit.event_cases.insert("types.event.other".to_owned());
    let error = validate(&wit, metadata).expect_err("duplicate rpc");
    assert!(
        error.to_string().contains("duplicate event rpc `done`"),
        "{error}"
    );
}

#[test]
fn rejects_direct_entry_with_api_metadata() {
    let mut metadata = metadata_contract();
    metadata
        .methods
        .insert("types.run".to_owned(), direct_entry());
    let mut direct = direct_entry();
    direct.since = Some(0);
    metadata.methods.insert("types.other".to_owned(), direct);
    let mut wit = wit_contract();
    wit.host_functions.insert("types.other".to_owned());
    let error = validate(&wit, metadata).expect_err("direct entry metadata");
    assert!(
        error.to_string().contains("cannot set API metadata"),
        "{error}"
    );
}

#[test]
fn omits_direct_entry_without_api_metadata() {
    let mut metadata = metadata_contract();
    metadata
        .methods
        .insert("types.direct".to_owned(), direct_entry());
    let mut wit = wit_contract();
    wit.host_functions.insert("types.direct".to_owned());
    let contract = validate(&wit, metadata).expect("valid direct entry");
    assert_eq!(contract.methods.len(), 1);
    assert_eq!(contract.methods[0].rpc, "run");
}

#[test]
fn rejects_deprecated_entry_without_replacement() {
    let mut metadata = metadata_contract();
    let entry = metadata.methods.get_mut("types.run").expect("method");
    entry.stability = Some(Stability::Deprecated);
    entry.deprecated_since = Some(2);
    let error = validate(&wit_contract(), metadata).expect_err("missing replacement");
    assert!(
        error.to_string().contains("requires replacement"),
        "{error}"
    );
}

#[test]
fn rejects_event_without_capability() {
    let mut metadata = metadata_contract();
    metadata
        .events
        .get_mut("types.event.done")
        .expect("event")
        .capability = None;
    let error = validate(&wit_contract(), metadata).expect_err("missing capability");
    assert!(
        error.to_string().contains("event requires a capability"),
        "{error}"
    );
}

#[test]
fn rejects_since_beyond_protocol_minor() {
    let mut metadata = metadata_contract();
    metadata.methods.get_mut("types.run").expect("method").since = Some(20);
    let error = validate(&wit_contract(), metadata).expect_err("future method");
    assert!(
        error.to_string().contains("exceeds protocol minor 19"),
        "{error}"
    );
}

#[test]
fn rejects_mismatched_package_id() {
    let mut metadata = metadata_contract();
    metadata.package.id = "kawi:plugin@9.9.9".to_owned();
    let error = validate(&wit_contract(), metadata).expect_err("package mismatch");
    assert!(
        error.to_string().contains("does not match WIT package"),
        "{error}"
    );
}

#[test]
fn rejects_event_with_mutation_flags() {
    let mut metadata = metadata_contract();
    metadata
        .events
        .get_mut("types.event.done")
        .expect("event")
        .mutates = true;
    let error = validate(&wit_contract(), metadata).expect_err("mutating event");
    assert!(
        error.to_string().contains("events cannot be interactive"),
        "{error}"
    );
}

#[test]
fn rejects_missing_kawi_interface_import() {
    let error = validate_imports(vec![], &wit_contract()).expect_err("missing import");
    assert!(error.to_string().contains("missing [types]"), "{error}");
}

#[test]
fn rejects_unknown_interface_import() {
    let imports = vec![ImportMetadata {
        interface: Some("unknown".to_owned()),
        prefix: None,
        capabilities: vec![],
    }];
    let error = validate_imports(imports, &wit_contract()).expect_err("unknown import");
    assert!(
        error.to_string().contains("unknown interface `unknown`"),
        "{error}"
    );
}

#[test]
fn rejects_invalid_wasi_prefix() {
    let imports = vec![
        ImportMetadata {
            interface: Some("types".to_owned()),
            prefix: None,
            capabilities: vec![],
        },
        ImportMetadata {
            interface: None,
            prefix: Some("wasi:cli".to_owned()),
            capabilities: vec![],
        },
    ];
    let error = validate_imports(imports, &wit_contract()).expect_err("invalid prefix");
    assert!(
        error.to_string().contains("must start with `wasi:`"),
        "{error}"
    );
}

#[test]
fn rejects_duplicate_import_prefix() {
    let wasi = ImportMetadata {
        interface: None,
        prefix: Some("wasi:cli/".to_owned()),
        capabilities: vec![],
    };
    let imports = vec![
        ImportMetadata {
            interface: Some("types".to_owned()),
            prefix: None,
            capabilities: vec![],
        },
        wasi,
        ImportMetadata {
            interface: None,
            prefix: Some("wasi:cli/".to_owned()),
            capabilities: vec![],
        },
    ];
    let error = validate_imports(imports, &wit_contract()).expect_err("duplicate prefix");
    assert!(
        error.to_string().contains("duplicate import prefix"),
        "{error}"
    );
}

#[test]
fn rejects_import_with_both_targets() {
    let imports = vec![ImportMetadata {
        interface: Some("types".to_owned()),
        prefix: Some("wasi:cli/".to_owned()),
        capabilities: vec![],
    }];
    let error = validate_imports(imports, &wit_contract()).expect_err("ambiguous import");
    assert!(
        error
            .to_string()
            .contains("exactly one of interface or prefix"),
        "{error}"
    );
}
