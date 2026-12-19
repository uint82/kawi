use std::collections::BTreeSet;

use anyhow::{bail, Result};

pub(crate) fn compare_keys(
    label: &str,
    actual: &BTreeSet<String>,
    expected: &BTreeSet<String>,
) -> Result<()> {
    let missing: Vec<_> = expected.difference(actual).map(String::as_str).collect();
    let extra: Vec<_> = actual.difference(expected).map(String::as_str).collect();
    if missing.is_empty() && extra.is_empty() {
        return Ok(());
    }
    bail!(
        "{label} metadata mismatch: missing [{}], extra [{}]",
        missing.join(", "),
        extra.join(", ")
    );
}
