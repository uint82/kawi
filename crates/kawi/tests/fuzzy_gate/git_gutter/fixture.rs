use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{ensure, Context, Result};
use portable_pty::CommandBuilder;

use super::workload::Workload;
use crate::corpus::IsolatedApp;

const CONFIG_RELATIVE: &str = "config/kawi/config.toml";
const CONFIG_TEXT: &str = "[editor]\ngit_signs = false\n";
const WORKSPACE_DIR: &str = "workspace";
const SAMPLE_NAME: &str = "sample.txt";
const USER_EMAIL: &str = "gate@example.com";
const USER_NAME: &str = "Kawi Gate";
const GIT_PREFIX: &str = "GIT_";
const GIT_CONFIG_GLOBAL_ENV: &str = "GIT_CONFIG_GLOBAL";
const GIT_CONFIG_NOSYSTEM_ENV: &str = "GIT_CONFIG_NOSYSTEM";
const GIT_NULL_CONFIG: &str = "/dev/null";
const NO_SYSTEM_CONFIG: &str = "1";
const MEMORY_REPORT_ENV: &str = "KAWI_PLUGIN_MEMORY_REPORT";

pub fn prepare(app: &IsolatedApp, workload: Workload) -> Result<PathBuf> {
    let workspace = workspace(app);
    fs::create_dir_all(&workspace)
        .with_context(|| format!("failed to create {}", workspace.display()))?;
    write_config(app)?;
    let sample = workspace.join(SAMPLE_NAME);
    fs::write(&sample, workload.fixture_text())
        .with_context(|| format!("failed to write {}", sample.display()))?;
    run_git(&workspace, &["init", "-q"])?;
    run_git(&workspace, &["config", "user.email", USER_EMAIL])?;
    run_git(&workspace, &["config", "user.name", USER_NAME])?;
    run_git(&workspace, &["add", "--", SAMPLE_NAME])?;
    run_git(
        &workspace,
        &["commit", "-q", "--no-gpg-sign", "-m", "initial"],
    )?;
    Ok(sample)
}

pub fn command(app: &IsolatedApp, sample: &Path, report: Option<&Path>) -> CommandBuilder {
    let mut command = app.command_in(sample, &workspace(app));
    for key in inherited_git_variables() {
        command.env_remove(key);
    }
    command.env(GIT_CONFIG_GLOBAL_ENV, GIT_NULL_CONFIG);
    command.env(GIT_CONFIG_NOSYSTEM_ENV, NO_SYSTEM_CONFIG);
    if let Some(report) = report {
        command.env(MEMORY_REPORT_ENV, report);
    }
    command
}

fn workspace(app: &IsolatedApp) -> PathBuf {
    app.root().join(WORKSPACE_DIR)
}

fn write_config(app: &IsolatedApp) -> Result<()> {
    let path = app.root().join(CONFIG_RELATIVE);
    let parent = path.parent().context("config path has no parent")?;
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;
    fs::write(&path, CONFIG_TEXT).with_context(|| format!("failed to write {}", path.display()))
}

fn run_git(root: &Path, args: &[&str]) -> Result<()> {
    let mut command = Command::new("git");
    for key in inherited_git_variables() {
        command.env_remove(key);
    }
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .env(GIT_CONFIG_GLOBAL_ENV, GIT_NULL_CONFIG)
        .env(GIT_CONFIG_NOSYSTEM_ENV, NO_SYSTEM_CONFIG);
    let output = command
        .output()
        .with_context(|| format!("failed to run git {args:?}"))?;
    ensure!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn inherited_git_variables() -> impl Iterator<Item = OsString> {
    std::env::vars_os()
        .map(|(key, _)| key)
        .filter(|key| key.to_string_lossy().starts_with(GIT_PREFIX))
}
