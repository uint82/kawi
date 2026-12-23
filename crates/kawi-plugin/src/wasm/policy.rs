use std::collections::BTreeSet;

use crate::capability::Capability;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportRule {
    pub prefix: &'static str,
    /// Any one of these capabilities authorizes the import. A read-only
    /// filesystem grant must not force the plugin to request write access.
    pub capabilities: &'static [Capability],
}

mod generated;

pub use generated::WASM_IMPORTS;
pub(crate) use generated::WIT_VERSION;

pub fn import_rule(name: &str) -> Option<&'static ImportRule> {
    WASM_IMPORTS
        .iter()
        .find(|rule| name.starts_with(rule.prefix))
}

pub fn import_capabilities(name: &str) -> Option<&'static [Capability]> {
    import_rule(name).map(|rule| rule.capabilities)
}

pub fn requested_import_capabilities<'a>(
    imports: impl IntoIterator<Item = &'a str>,
    requested: &BTreeSet<Capability>,
) -> BTreeSet<Capability> {
    imports
        .into_iter()
        .filter_map(import_capabilities)
        .flatten()
        .filter(|capability| requested.contains(capability))
        .copied()
        .collect()
}

pub fn missing_import_capabilities<'a>(
    imports: impl IntoIterator<Item = &'a str>,
    requested: &BTreeSet<Capability>,
    granted: &BTreeSet<Capability>,
) -> Vec<Capability> {
    let mut missing = BTreeSet::new();
    for import in imports {
        let Some(capabilities) = import_capabilities(import) else {
            continue;
        };
        if capabilities
            .iter()
            .any(|capability| requested.contains(capability) && granted.contains(capability))
        {
            continue;
        }
        if let Some(capability) = capabilities
            .iter()
            .find(|capability| requested.contains(capability))
        {
            missing.insert(*capability);
        }
    }
    missing.into_iter().collect()
}

pub fn unauthorized_imports<'a>(
    imports: impl IntoIterator<Item = &'a str>,
    requested: &BTreeSet<Capability>,
) -> Vec<&'a str> {
    imports
        .into_iter()
        .filter(|name| match import_capabilities(name) {
            None => true,
            Some(capabilities) => {
                !capabilities.is_empty()
                    && !capabilities
                        .iter()
                        .any(|capability| requested.contains(capability))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
