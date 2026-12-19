use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractMetadata {
    pub(crate) imports: Vec<ImportMetadata>,
    pub(crate) package: PackageMetadata,
    pub(crate) methods: BTreeMap<String, EntryMetadata>,
    pub(crate) events: BTreeMap<String, EntryMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct PackageMetadata {
    pub(crate) id: String,
    pub(crate) protocol_minor: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImportMetadata {
    pub(crate) interface: Option<String>,
    pub(crate) prefix: Option<String>,
    pub(crate) capabilities: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct EntryMetadata {
    pub(crate) rpc: RpcSpec,
    pub(crate) since: Option<u64>,
    pub(crate) stability: Option<Stability>,
    pub(crate) deprecated_since: Option<u64>,
    pub(crate) replacement: Option<String>,
    pub(crate) capability: Option<String>,
    #[serde(default)]
    pub(crate) interactive: bool,
    #[serde(default)]
    pub(crate) mutates: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum RpcSpec {
    Name(String),
    Disabled(bool),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stability {
    Stable,
    Experimental,
    Deprecated,
}

pub(crate) fn load(path: &Path) -> Result<ContractMetadata> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read metadata {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("invalid metadata in {}", path.display()))
}
