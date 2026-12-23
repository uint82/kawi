use std::collections::{BTreeMap, BTreeSet};

use anyhow::{anyhow, bail, Context, Result};

use crate::imports;
use crate::keys::compare_keys;
use crate::metadata::{ContractMetadata, EntryMetadata, RpcSpec, Stability};
use crate::names;
use crate::wit::WitContract;

#[derive(Debug)]
pub(crate) struct ValidatedContract {
    pub(crate) contract_version: String,
    pub(crate) protocol_minor: u64,
    pub(crate) methods: Vec<ApiEntry>,
    pub(crate) events: Vec<ApiEntry>,
    pub(crate) imports: Vec<ImportRuleData>,
}

#[derive(Debug)]
pub(crate) struct ApiEntry {
    pub(crate) rpc: String,
    pub(crate) maturity: Maturity,
    pub(crate) capability: Option<String>,
    pub(crate) interactive: bool,
    pub(crate) mutates: bool,
}

#[derive(Debug)]
pub(crate) enum Maturity {
    Stable {
        since: u64,
    },
    Experimental {
        since: u64,
    },
    Deprecated {
        since: u64,
        deprecated_since: u64,
        replacement: String,
    },
}

#[derive(Debug)]
pub(crate) struct ImportRuleData {
    pub(crate) prefix: String,
    pub(crate) capabilities: Vec<String>,
}

#[derive(Clone, Copy)]
enum EntryKind {
    Method,
    Event,
}

pub(crate) fn validate(wit: &WitContract, metadata: ContractMetadata) -> Result<ValidatedContract> {
    if metadata.package.id != wit.package_id {
        bail!(
            "metadata package `{}` does not match WIT package `{}`",
            metadata.package.id,
            wit.package_id
        );
    }
    let contract_version = wit
        .package_id
        .rsplit_once('@')
        .map(|(_, version)| version.to_owned())
        .ok_or_else(|| anyhow!("WIT package `{}` has no version", wit.package_id))?;
    let protocol_minor = metadata.package.protocol_minor;
    let method_keys = metadata.methods.keys().cloned().collect();
    compare_keys("host method", &method_keys, &wit.host_functions)?;
    let event_keys = metadata.events.keys().cloned().collect();
    compare_keys("event", &event_keys, &wit.event_cases)?;
    let methods = validate_entries(
        "method",
        metadata.methods,
        EntryKind::Method,
        protocol_minor,
    )?;
    let events = validate_entries("event", metadata.events, EntryKind::Event, protocol_minor)?;
    let imports = imports::validate_imports(metadata.imports, wit)?;
    Ok(ValidatedContract {
        contract_version,
        protocol_minor,
        methods,
        events,
        imports,
    })
}

fn validate_entries(
    label: &str,
    entries: BTreeMap<String, EntryMetadata>,
    kind: EntryKind,
    protocol_minor: u64,
) -> Result<Vec<ApiEntry>> {
    let mut validated = Vec::with_capacity(entries.len());
    for (key, metadata) in entries {
        if let Some(entry) = validate_entry(&key, metadata, kind, protocol_minor)? {
            validated.push(entry);
        }
    }
    validated.sort_by(|left, right| left.rpc.cmp(&right.rpc));
    reject_duplicate_rpcs(label, &validated)?;
    Ok(validated)
}

fn reject_duplicate_rpcs(label: &str, entries: &[ApiEntry]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for entry in entries {
        if !seen.insert(entry.rpc.as_str()) {
            bail!("duplicate {label} rpc `{}`", entry.rpc);
        }
    }
    Ok(())
}

fn validate_entry(
    key: &str,
    metadata: EntryMetadata,
    kind: EntryKind,
    protocol_minor: u64,
) -> Result<Option<ApiEntry>> {
    let rpc = match &metadata.rpc {
        RpcSpec::Name(name) => {
            if name.trim().is_empty() || name != name.trim() {
                bail!("{key}: invalid rpc name `{name}`");
            }
            name.clone()
        }
        RpcSpec::Disabled(true) => bail!("{key}: rpc must be a string or false"),
        RpcSpec::Disabled(false) => {
            validate_disabled(key, &metadata)?;
            return Ok(None);
        }
    };
    let since = metadata
        .since
        .ok_or_else(|| anyhow!("{key}: missing since"))?;
    if since > protocol_minor {
        bail!("{key}: since {since} exceeds protocol minor {protocol_minor}");
    }
    let stability = metadata
        .stability
        .ok_or_else(|| anyhow!("{key}: missing stability"))?;
    let maturity = validate_maturity(key, &metadata, since, stability, protocol_minor)?;
    validate_flags(key, kind, metadata.interactive, metadata.mutates)?;
    let capability = validate_capability(key, kind, metadata.capability)?;
    Ok(Some(ApiEntry {
        rpc,
        maturity,
        capability,
        interactive: metadata.interactive,
        mutates: metadata.mutates,
    }))
}

fn validate_disabled(key: &str, metadata: &EntryMetadata) -> Result<()> {
    if has_api_metadata(metadata) {
        bail!("{key}: rpc = false entry cannot set API metadata");
    }
    Ok(())
}

fn has_api_metadata(metadata: &EntryMetadata) -> bool {
    metadata.since.is_some()
        || metadata.stability.is_some()
        || metadata.deprecated_since.is_some()
        || metadata.replacement.is_some()
        || metadata.capability.is_some()
        || metadata.interactive
        || metadata.mutates
}

fn validate_maturity(
    key: &str,
    metadata: &EntryMetadata,
    since: u64,
    stability: Stability,
    protocol_minor: u64,
) -> Result<Maturity> {
    match stability {
        Stability::Stable => {
            reject_deprecation_data(key, metadata)?;
            Ok(Maturity::Stable { since })
        }
        Stability::Experimental => {
            reject_deprecation_data(key, metadata)?;
            Ok(Maturity::Experimental { since })
        }
        Stability::Deprecated => validate_deprecated(key, metadata, since, protocol_minor),
    }
}

fn reject_deprecation_data(key: &str, metadata: &EntryMetadata) -> Result<()> {
    if metadata.deprecated_since.is_some() || metadata.replacement.is_some() {
        bail!("{key}: only deprecated entries may set deprecated-since or replacement");
    }
    Ok(())
}

fn validate_deprecated(
    key: &str,
    metadata: &EntryMetadata,
    since: u64,
    protocol_minor: u64,
) -> Result<Maturity> {
    let deprecated_since = metadata
        .deprecated_since
        .ok_or_else(|| anyhow!("{key}: deprecated entry requires deprecated-since"))?;
    let replacement = metadata
        .replacement
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("{key}: deprecated entry requires replacement"))?;
    if deprecated_since < since {
        bail!("{key}: deprecated-since {deprecated_since} precedes since {since}");
    }
    if deprecated_since > protocol_minor {
        bail!("{key}: deprecated-since {deprecated_since} exceeds protocol minor {protocol_minor}");
    }
    Ok(Maturity::Deprecated {
        since,
        deprecated_since,
        replacement: replacement.to_owned(),
    })
}

fn validate_flags(key: &str, kind: EntryKind, interactive: bool, mutates: bool) -> Result<()> {
    if matches!(kind, EntryKind::Event) && (interactive || mutates) {
        bail!("{key}: events cannot be interactive or mutating");
    }
    Ok(())
}

fn validate_capability(
    key: &str,
    kind: EntryKind,
    capability: Option<String>,
) -> Result<Option<String>> {
    match (kind, capability) {
        (EntryKind::Event, None) => bail!("{key}: event requires a capability"),
        (_, Some(capability)) => names::capability_variant(&capability)
            .map(Some)
            .with_context(|| format!("{key}: capability `{capability}`")),
        (EntryKind::Method, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests;
