use std::collections::BTreeSet;

use anyhow::{anyhow, bail, Context, Result};

use crate::keys::compare_keys;
use crate::metadata::ImportMetadata;
use crate::names;
use crate::validate::ImportRuleData;
use crate::wit::WitContract;

pub(crate) fn validate_imports(
    imports: Vec<ImportMetadata>,
    wit: &WitContract,
) -> Result<Vec<ImportRuleData>> {
    let mut rules = Vec::with_capacity(imports.len());
    let mut interfaces = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for import in imports {
        let prefix = resolve_import_prefix(&import, wit, &mut interfaces)?;
        if !prefixes.insert(prefix.clone()) {
            bail!("duplicate import prefix `{prefix}`");
        }
        let capabilities = import
            .capabilities
            .into_iter()
            .map(|capability| {
                names::capability_variant(&capability)
                    .with_context(|| format!("import `{prefix}` capability `{capability}`"))
            })
            .collect::<Result<Vec<_>>>()?;
        rules.push(ImportRuleData {
            prefix,
            capabilities,
        });
    }
    compare_keys(
        "Kawi interface import",
        &interfaces,
        &wit.importable_interfaces,
    )?;
    Ok(rules)
}

fn resolve_import_prefix(
    import: &ImportMetadata,
    wit: &WitContract,
    interfaces: &mut BTreeSet<String>,
) -> Result<String> {
    match (import.interface.as_deref(), import.prefix.as_deref()) {
        (Some(name), None) => {
            let id = wit
                .interface_ids
                .get(name)
                .ok_or_else(|| anyhow!("import references unknown interface `{name}`"))?;
            if !interfaces.insert(name.to_owned()) {
                bail!("duplicate Kawi interface import `{name}`");
            }
            Ok(id.clone())
        }
        (None, Some(prefix)) => {
            if !prefix.starts_with("wasi:") || !prefix.ends_with('/') {
                bail!("WASI import prefix `{prefix}` must start with `wasi:` and end with `/`");
            }
            Ok(prefix.to_owned())
        }
        _ => bail!("import must set exactly one of interface or prefix"),
    }
}
