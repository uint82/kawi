use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

pub(crate) fn write_or_check(files: &[(PathBuf, String)], check: bool) -> Result<()> {
    for (path, content) in files {
        if check {
            check_file(path, content)?;
        } else {
            write_file(path, content)?;
        }
    }
    Ok(())
}

fn check_file(path: &Path, expected: &str) -> Result<()> {
    let actual = fs::read_to_string(path)
        .with_context(|| format!("failed to read generated file {}", path.display()))?;
    if actual != expected {
        bail!(
            "{} is out of date; run plugin-contract to regenerate it",
            path.display()
        );
    }
    Ok(())
}

fn write_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))
}
