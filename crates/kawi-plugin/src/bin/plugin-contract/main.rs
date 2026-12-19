use std::path::PathBuf;

use anyhow::{bail, Result};

mod imports;
mod keys;
mod metadata;
mod names;
mod output;
mod render;
mod validate;
mod wit;

const WIT_PATH: &str = "../kawi-plugin-sdk/wit/plugin.wit";
const METADATA_PATH: &str = "../kawi-plugin-sdk/wit/plugin.metadata.toml";
const API_OUTPUT: &str = "src/api_maturity/generated.rs";
const POLICY_OUTPUT: &str = "src/wasm/policy/generated.rs";

fn main() -> Result<()> {
    let check = parse_mode()?;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let metadata = metadata::load(&root.join(METADATA_PATH))?;
    let wit = wit::load(&root.join(WIT_PATH))?;
    let contract = validate::validate(&wit, metadata)?;
    let files = [
        (root.join(API_OUTPUT), render::api(&contract)?),
        (root.join(POLICY_OUTPUT), render::policy(&contract)),
    ];
    output::write_or_check(&files, check)
}

fn parse_mode() -> Result<bool> {
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    let extra = args.next();
    match (mode.as_deref(), extra.as_deref()) {
        (None, None) => Ok(false),
        (Some("--check"), None) => Ok(true),
        _ => bail!("usage: plugin-contract [--check]"),
    }
}
