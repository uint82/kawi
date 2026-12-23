use anyhow::{bail, Result};

use crate::validate::{Maturity, ValidatedContract};

pub(crate) fn api(contract: &ValidatedContract) -> Result<String> {
    let mut output = String::new();
    output.push_str("use super::{ApiMaturity, Event, HostMethod};\n");
    output.push_str("use crate::capability::Capability;\n\n");
    push_line(
        &mut output,
        &format!(
            "pub(crate) const METADATA_PROTOCOL_MINOR: u64 = {};",
            contract.protocol_minor
        ),
    );
    output.push('\n');
    output.push_str("#[rustfmt::skip]\n");
    output.push_str("pub(crate) const HOST_METHOD_ENTRIES: &[HostMethod] = &[\n");
    for entry in &contract.methods {
        let line = format!(
            "    HostMethod {{ name: {:?}, maturity: {}, capability: {}, interactive: {}, mutates: {} }},",
            entry.rpc,
            maturity(&entry.maturity),
            optional_capability(entry.capability.as_deref()),
            entry.interactive,
            entry.mutates
        );
        push_line(&mut output, &line);
    }
    output.push_str("];\n\n");
    output.push_str("#[rustfmt::skip]\n");
    output.push_str("pub(crate) const HOST_METHOD_NAMES: &[&str] = &[\n");
    for entry in &contract.methods {
        push_line(&mut output, &format!("    {:?},", entry.rpc));
    }
    output.push_str("];\n\n");
    output.push_str("#[rustfmt::skip]\n");
    output.push_str("pub(crate) const EVENT_ENTRIES: &[Event] = &[\n");
    for entry in &contract.events {
        let Some(capability) = entry.capability.as_deref() else {
            bail!("event `{}` has no capability", entry.rpc);
        };
        let line = format!(
            "    Event {{ name: {:?}, maturity: {}, capability: Capability::{} }},",
            entry.rpc,
            maturity(&entry.maturity),
            capability,
        );
        push_line(&mut output, &line);
    }
    output.push_str("];\n\n");
    output.push_str("#[rustfmt::skip]\n");
    output.push_str("pub(crate) const EVENT_NAMES: &[&str] = &[\n");
    for entry in &contract.events {
        push_line(&mut output, &format!("    {:?},", entry.rpc));
    }
    output.push_str("];\n");
    Ok(output)
}

pub(crate) fn policy(contract: &ValidatedContract) -> String {
    let mut output = String::new();
    output.push_str("use super::ImportRule;\n");
    output.push_str("use crate::capability::Capability;\n\n");
    push_line(
        &mut output,
        &format!(
            "pub(crate) const WIT_VERSION: &str = {:?};",
            contract.contract_version
        ),
    );
    output.push('\n');
    output.push_str("#[rustfmt::skip]\n");
    output.push_str("pub const WASM_IMPORTS: &[ImportRule] = &[\n");
    for rule in &contract.imports {
        let capabilities = if rule.capabilities.is_empty() {
            "&[]".to_owned()
        } else {
            let names = rule
                .capabilities
                .iter()
                .map(|name| format!("Capability::{name}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("&[{names}]")
        };
        let line = format!(
            "    ImportRule {{ prefix: {:?}, capabilities: {} }},",
            rule.prefix, capabilities
        );
        push_line(&mut output, &line);
    }
    output.push_str("];\n");
    output
}

fn maturity(value: &Maturity) -> String {
    match value {
        Maturity::Stable { since } => format!("ApiMaturity::stable({since})"),
        Maturity::Experimental { since } => format!("ApiMaturity::experimental({since})"),
        Maturity::Deprecated {
            since,
            deprecated_since,
            replacement,
        } => format!("ApiMaturity::deprecated({since}, {deprecated_since}, {replacement:?})"),
    }
}

fn optional_capability(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Some(Capability::{name})"),
        None => "None".to_owned(),
    }
}

fn push_line(output: &mut String, line: &str) {
    output.push_str(line);
    output.push('\n');
}

#[cfg(test)]
mod tests;
