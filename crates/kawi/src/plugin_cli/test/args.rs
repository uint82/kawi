use std::path::PathBuf;

use anyhow::{bail, Result};

#[derive(Debug)]
pub struct TestOptions {
    pub directory: PathBuf,
    pub no_build: bool,
}

pub fn parse(args: &[String]) -> Result<TestOptions> {
    let mut directory = None;
    let mut no_build = false;
    for argument in args {
        if argument == "--no-build" {
            if no_build {
                bail!("unexpected argument: {argument}");
            }
            no_build = true;
        } else if argument.starts_with('-') || directory.replace(PathBuf::from(argument)).is_some()
        {
            bail!("unexpected argument: {argument}");
        }
    }
    Ok(TestOptions {
        directory: directory.unwrap_or_else(|| PathBuf::from(".")),
        no_build,
    })
}
