use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;

use anyhow::{ensure, Context, Result};
use portable_pty::CommandBuilder;

use crate::corpus::{IsolatedApp, SAMPLE_FIRST_LINE};

pub const PLUGIN_NAME: &str = "formatter";
pub const SAMPLE_NAME: &str = "sample.rs";
pub const OTHER_NAME: &str = "other.rs";
pub const SHIM_DIR: &str = "data/kawi/plugins/formatter/shim";
pub const SHIM_MODE: &str = "shim-mode";
pub const SHIM_FIFO: &str = "shim.fifo";
pub const CAPTURE_NAME: &str = "captured-input.txt";
pub const SETTINGS_PATH: &str = "config/kawi/plugins.toml";
pub const MEMORY_REPORT_ENV: &str = "KAWI_PLUGIN_MEMORY_REPORT";
pub const LARGE_SOURCE_LIMIT: usize = 1_048_000;
pub const LARGE_FIRST_LINE: &str = "fn f0(x:i32)->i32{";
pub const LARGE_FORMATTED_FIRST_LINE: &str = "fn f0(x: i32) -> i32 {";
pub const SMALL_SOURCE: &str =
    "// first sample line\nfn main(){let value=1;println!(\"{}\",value);}\n";
pub const SMALL_FORMATTED: &str =
    "// first sample line\nfn main() {\n    let value = 1;\n    println!(\"{}\", value);\n}\n";
pub const SMALL_ORIGINAL_LINE: &str = "fn main(){let value=1;println!(\"{}\",value);}";
pub const SMALL_FORMATTED_LINE: &str = "let value = 1;";
pub const PARSE_ERROR_SOURCE: &str = "// first sample line\nfn main( {\n";
pub const PARSE_ERROR_PREFIX: &str = "Formatter: rustfmt exited with status 1";
pub const TIMEOUT_MESSAGE: &str = "Formatter: rustfmt timed out";
pub const TIMEOUT_100_MESSAGE: &str = "Formatter: rustfmt timed out after 100 ms";
pub const SPAWN_MESSAGE: &str = "Formatter: rustfmt could not start";
pub const EDIT_ACTION: &[u8] = b"x";
pub const FORMAT_COMMAND: &[u8] = b":formatter.format-buffer\r";
pub const SAVE_COMMAND: &[u8] = b":w\r";
pub const UNDO_COMMAND: &[u8] = b"u";
pub const CLOSE_COMMAND: &[u8] = b":bd!\r";
pub const SWITCH_COMMAND: &[u8] = b":e other.rs\r";
pub const RESTART_COMMAND: &[u8] = b":plugin restart formatter\r";
pub const DISABLE_COMMAND: &[u8] = b":plugin disable formatter\r";

pub fn small_source() -> String {
    SMALL_SOURCE.to_string()
}

pub fn large_source() -> String {
    let mut text = format!("// {SAMPLE_FIRST_LINE}\n");
    let mut index = 0;
    loop {
        let block = function_block(index);
        if text.len() + block.len() > LARGE_SOURCE_LIMIT {
            break;
        }
        text.push_str(&block);
        index += 1;
    }
    text
}

fn function_block(index: usize) -> String {
    let mut block = format!("fn f{index}(x:i32)->i32{{\n");
    for value in 0..10 {
        block.push_str(&format!(
            "let formatted_value_{value}=x*{}+{}+{};\n",
            value + 1,
            1_000_000 + value,
            2_000_000 + value
        ));
    }
    block.push_str("formatted_value_0\n}\n");
    block
}

pub fn parse_error_source() -> String {
    PARSE_ERROR_SOURCE.to_string()
}

pub fn gate_workspace() -> PathBuf {
    std::env::temp_dir().join(format!("kawi-formatter-gate-{}", process::id()))
}

pub fn fresh_workspace(app: &IsolatedApp) -> PathBuf {
    let workspace = app.root().join("workspace");
    let _ = fs::remove_dir_all(&workspace);
    workspace
}

pub fn prepare(workspace: &Path, text: &str) -> Result<PathBuf> {
    fs::create_dir_all(workspace)
        .with_context(|| format!("failed to create {}", workspace.display()))?;
    let sample = workspace.join(SAMPLE_NAME);
    fs::write(&sample, text).with_context(|| format!("failed to write {}", sample.display()))?;
    Ok(sample)
}

pub fn add_other_file(workspace: &Path) -> Result<PathBuf> {
    let path = workspace.join(OTHER_NAME);
    let text = format!("// {SAMPLE_FIRST_LINE}\nfn other() {{}}\n");
    fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn write_settings(app: &IsolatedApp, after_save: bool, timeout_ms: u64) -> Result<()> {
    let path = app.root().join(SETTINGS_PATH);
    let parent = path.parent().context("settings path has no parent")?;
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;
    let text =
        format!("[{PLUGIN_NAME}]\nformat_after_save = {after_save}\ntimeout_ms = {timeout_ms}\n");
    fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))
}

pub fn plugin_dir(app: &IsolatedApp) -> PathBuf {
    app.root().join("data/kawi/plugins").join(PLUGIN_NAME)
}

pub fn capture_path(app: &IsolatedApp) -> PathBuf {
    plugin_dir(app).join(CAPTURE_NAME)
}

pub fn shim_dir(app: &IsolatedApp) -> PathBuf {
    app.root().join(SHIM_DIR)
}

pub fn mode_path(workspace: &Path) -> PathBuf {
    workspace.join(SHIM_MODE)
}

pub fn fifo_path(workspace: &Path) -> PathBuf {
    workspace.join(SHIM_FIFO)
}

pub fn write_mode(workspace: &Path, mode: &str) -> Result<()> {
    let path = mode_path(workspace);
    fs::write(&path, format!("{mode}\n"))
        .with_context(|| format!("failed to write {}", path.display()))
}

pub fn command(
    app: &IsolatedApp,
    sample: &Path,
    report: Option<&Path>,
    path: Option<&Path>,
) -> CommandBuilder {
    let workspace = sample.parent().unwrap_or_else(|| Path::new("/tmp"));
    let mut command = app.command_in(sample, workspace);
    if let Some(report) = report {
        command.env(MEMORY_REPORT_ENV, report);
    }
    if let Some(path) = path {
        command.env("PATH", path);
    }
    command
}

pub fn create_fifo(path: &Path) -> Result<()> {
    let c_path = CString::new(path.as_os_str().as_bytes()).context("fifo path has nul byte")?;
    let result = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
    ensure!(
        result == 0,
        "failed to create fifo {}: {}",
        path.display(),
        std::io::Error::last_os_error()
    );
    Ok(())
}

pub fn read_capture(app: &IsolatedApp) -> Result<Option<String>> {
    let path = capture_path(app);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("failed to read {}", path.display())),
    }
}

pub fn wait_for_capture(app: &IsolatedApp, expected: &str) -> Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if read_capture(app)?.as_deref() == Some(expected) {
            return Ok(());
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "formatter input capture did not match expected text"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn make_executable(path: &Path) -> Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
        .with_context(|| format!("failed to make {} executable", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_source_nears_the_buffer_limit_within_the_line_limit() {
        let text = large_source();
        assert!(text.len() <= 1024 * 1024);
        assert!(text.len() * 100 >= LARGE_SOURCE_LIMIT * 99);
        assert!(text.lines().count() < 50_000);
        assert!(text.lines().nth(1).unwrap().starts_with(LARGE_FIRST_LINE));
    }

    #[test]
    fn fixtures_start_with_the_expected_marker() {
        for text in [small_source(), large_source(), parse_error_source()] {
            assert!(text.starts_with(&format!("// {SAMPLE_FIRST_LINE}\n")));
        }
    }
}
