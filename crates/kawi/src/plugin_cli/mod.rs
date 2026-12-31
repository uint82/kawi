mod api;
mod build;
mod inspect;
mod scaffold;
mod test;

#[cfg(all(test, feature = "wasm"))]
mod tests;

use anyhow::{bail, Result};

const USAGE: &str = "\
Usage:
  kawi plugin new <name> [--sdk-path <path>]
  kawi plugin build [directory]
  kawi plugin inspect [directory]
  kawi plugin test [directory] [--no-build]
  kawi plugin api [--json]

The build, inspect, and test commands require the wasm feature and a wasm plugin directory.
`kawi plugin test` builds the plugin and runs every tests/*.json case.
The default SDK is fetched from crates.io. Use --sdk-path for an unreleased checkout.";

pub(crate) fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("api") => api::run(&args[1..]),
        Some("new") => scaffold::run(&args[1..]),
        Some("build") => build::run(&args[1..]),
        Some("inspect") => inspect::run(&args[1..]),
        Some("test") => test::run(&args[1..]),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            Ok(())
        }
        Some(command) => bail!("unknown plugin command: {command}\n{USAGE}"),
        None => {
            println!("{USAGE}");
            Ok(())
        }
    }
}
