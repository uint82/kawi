use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

pub fn discover(plugin_dir: &Path) -> Result<Vec<PathBuf>> {
    let tests_dir = plugin_dir.join("tests");
    let entries = fs::read_dir(&tests_dir)
        .with_context(|| format!("cannot read test directory {}", tests_dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry =
            entry.with_context(|| format!("cannot read test directory {}", tests_dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        let is_file = entry
            .file_type()
            .with_context(|| format!("cannot inspect {}", path.display()))?
            .is_file();
        if is_file {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        bail!("no test cases found in {}", tests_dir.display());
    }
    Ok(files)
}

pub fn read_case(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

pub fn default_name(path: &Path) -> Result<String> {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::to_string)
        .with_context(|| format!("test file has no valid name: {}", path.display()))
}
