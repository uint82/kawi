use std::collections::BTreeSet;

use crate::error::PluginError;

use super::policy::WIT_VERSION;

const CONTRACT_PACKAGE: &str = "kawi:plugin";
const CONTRACT_PREFIX: &str = "kawi:plugin/";

pub(crate) fn validate_contract_imports(imports: &[String]) -> Result<(), PluginError> {
    let mismatches = contract_mismatches(imports);
    if mismatches.is_empty() {
        return Ok(());
    }
    let required = format!("{CONTRACT_PACKAGE}@{WIT_VERSION}");
    let found = mismatches.into_iter().collect::<Vec<_>>().join(", ");
    Err(PluginError::Initialize(format!(
        "component contract mismatch: required {required}, found {found}; rebuild the plugin against {required}"
    )))
}

fn contract_mismatches(imports: &[String]) -> BTreeSet<String> {
    let mut mismatches = BTreeSet::new();
    for import in imports {
        let Some(interface) = import.strip_prefix(CONTRACT_PREFIX) else {
            continue;
        };
        match interface.rsplit_once('@') {
            Some((_, version)) if version == WIT_VERSION => {}
            Some((_, version)) => {
                mismatches.insert(format!("{CONTRACT_PACKAGE}@{version}"));
            }
            None => {
                mismatches.insert(format!("unversioned import {import}"));
            }
        }
    }
    mismatches
}

#[cfg(test)]
mod tests;
