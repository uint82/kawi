#[cfg(test)]
mod action_tests;
#[cfg(any(feature = "wasm", test))]
mod actions;
mod args;
#[cfg(any(feature = "wasm", test))]
mod callback;
#[cfg(feature = "wasm")]
mod case;
#[cfg(any(feature = "wasm", test))]
mod files;
#[cfg(any(feature = "wasm", test))]
mod job;
#[cfg(any(feature = "wasm", test))]
mod matcher;
#[cfg(test)]
mod matcher_tests;
#[cfg(any(feature = "wasm", test))]
mod model;
#[cfg(test)]
mod parse_tests;
#[cfg(any(feature = "wasm", test))]
mod paths;
#[cfg(feature = "wasm")]
mod report;
#[cfg(any(feature = "wasm", test))]
mod requests;
#[cfg(feature = "wasm")]
mod responder;
#[cfg(any(feature = "wasm", test))]
mod script;
#[cfg(feature = "wasm")]
mod steps;
#[cfg(any(feature = "wasm", test))]
mod syntax;
#[cfg(test)]
mod test_support;

#[cfg(feature = "wasm")]
use std::io::{self, Write};
#[cfg(feature = "wasm")]
use std::path::Path;
#[cfg(feature = "wasm")]
use std::process;

#[cfg(feature = "wasm")]
use anyhow::{Context, Result};
#[cfg(feature = "wasm")]
use serde_json::Value;

#[cfg(feature = "wasm")]
use case::CaseFailure;

#[cfg(not(feature = "wasm"))]
pub(super) fn run(args: &[String]) -> anyhow::Result<()> {
    let options = args::parse(args)?;
    let _ = (options.directory, options.no_build);
    anyhow::bail!("plugin test requires the wasm feature")
}

#[cfg(feature = "wasm")]
pub(super) fn run(args: &[String]) -> Result<()> {
    let options = args::parse(args)?;
    let plugin_dir = options
        .directory
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", options.directory.display()))?;
    if !options.no_build {
        let directory = plugin_dir
            .to_str()
            .context("plugin directory is not valid UTF-8")?;
        super::build::run(&[directory.to_string()])?;
    }
    let files = files::discover(&plugin_dir)?;
    let total = files.len();
    let mut passed = 0;
    for (index, file) in files.iter().enumerate() {
        let display = file.strip_prefix(&plugin_dir).unwrap_or(file);
        let default_name = files::default_name(file)?;
        match run_file(&plugin_dir, file, &default_name) {
            Ok(name) => {
                println!("ok {} - {name}", display.display());
                passed += 1;
            }
            Err(error) => {
                let (name, failure) = *error;
                report::print_failure(display, &name, &failure);
                report::print_summary(passed, 1, total - index - 1);
                let _ = io::stdout().flush();
                process::exit(1);
            }
        }
    }
    report::print_summary(passed, 0, 0);
    Ok(())
}

#[cfg(feature = "wasm")]
fn run_file(
    plugin_dir: &Path,
    file: &Path,
    default_name: &str,
) -> Result<String, Box<(String, CaseFailure)>> {
    let text = files::read_case(file).map_err(|error| {
        Box::new((
            default_name.to_string(),
            CaseFailure::before_start(error.to_string()),
        ))
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|error| {
        Box::new((
            default_name.to_string(),
            CaseFailure::before_start(format!("invalid case JSON: {error}")),
        ))
    })?;
    let parsed = script::parse_case(&value, default_name).map_err(|error| {
        Box::new((
            default_name.to_string(),
            CaseFailure::before_start(format!("invalid case: {error}")),
        ))
    })?;
    let name = parsed.name.clone();
    case::run_case(plugin_dir, parsed).map_err(|failure| Box::new((name.clone(), failure)))?;
    Ok(name)
}
