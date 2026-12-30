use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use portable_pty::CommandBuilder;

use super::workload::Workload;
use super::PLUGIN_NAME;
use crate::corpus::IsolatedApp;

const PLUGIN_SOURCE: &str = "../../../kawi-markers-plugin";
const WORKSPACE_DIR: &str = "workspace";
const SAMPLE_NAME: &str = "sample.txt";
const MEMORY_REPORT_ENV: &str = "KAWI_PLUGIN_MEMORY_REPORT";

pub fn prepare(app: &IsolatedApp, workload: Workload) -> Result<PathBuf> {
    write_sample(app, &workload.fixture_text())
}

pub fn write_sample(app: &IsolatedApp, text: &str) -> Result<PathBuf> {
    let workspace = workspace(app);
    fs::create_dir_all(&workspace)
        .with_context(|| format!("failed to create {}", workspace.display()))?;
    let sample = workspace.join(SAMPLE_NAME);
    fs::write(&sample, text).with_context(|| format!("failed to write {}", sample.display()))?;
    Ok(sample)
}

pub fn command(app: &IsolatedApp, sample: &Path, report: Option<&Path>) -> CommandBuilder {
    let mut command = app.command_in(sample, &workspace(app));
    if let Some(report) = report {
        command.env(MEMORY_REPORT_ENV, report);
    }
    command
}

pub fn install_baseline(app: &IsolatedApp) -> Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(PLUGIN_SOURCE);
    ensure!(
        source.is_dir(),
        "markers baseline source is missing at {}; check out kawi-markers-plugin beside kawi and rebuild it against the current contract",
        source.display()
    );
    app.install_source(PLUGIN_NAME, &source)
}

fn workspace(app: &IsolatedApp) -> PathBuf {
    app.root().join(WORKSPACE_DIR)
}
