use anyhow::{bail, Result};

pub(crate) fn capability_variant(name: &str) -> Result<String> {
    if name.is_empty() {
        bail!("capability name cannot be empty");
    }
    let mut variant = String::new();
    for segment in name.split(['.', '_']) {
        let bytes = segment.as_bytes();
        if bytes.is_empty()
            || !bytes[0].is_ascii_lowercase()
            || !bytes[1..]
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        {
            bail!("invalid capability `{name}`");
        }
        variant.push((bytes[0] as char).to_ascii_uppercase());
        variant.push_str(&segment[1..]);
    }
    Ok(variant)
}

#[cfg(test)]
mod tests;
