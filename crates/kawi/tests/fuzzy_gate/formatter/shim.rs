use std::env;
use std::fs::{self, OpenOptions};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use super::fixture;
use crate::corpus::IsolatedApp;
use crate::session::Session;

const SHIM_NAME: &str = "rustfmt";
const CAPTURE_MARKER: &str = "capture-enabled";
const READY_NAME: &str = "shim-ready";
pub const OUTPUT_MODE: &str = "output";
pub const SLOW_MODE: &str = "slow";
pub const NO_READ_MODE: &str = "no-read";
const POLL_INTERVAL: Duration = Duration::from_millis(1);

const SHIM_SOURCE: &str = r#"
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process;

const TARGET_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
const OUTPUT_CHUNK: usize = 64 * 1024;
const ORIGINAL_MARKER: &[u8] = b"fn f0(x:i32)->i32{";
const FORMATTED_MARKER: &[u8] = b"fn f0(x: i32) -> i32 {";
const READ_LIMIT: usize = 2_000_000;

fn main() {
    if let Err(error) = run() {
        eprintln!("shim error: {error}");
        process::exit(1);
    }
}

fn run() -> io::Result<()> {
    let cwd = env::current_dir()?;
    let exe = env::current_exe()?;
    let shim_dir = exe.parent().ok_or(io::ErrorKind::NotFound)?;
    let plugin_dir = shim_dir.parent().ok_or(io::ErrorKind::NotFound)?;
    let mode = fs::read_to_string(cwd.join("shim-mode"))?;
    if mode.trim() == "no-read" {
        fs::write(plugin_dir.join("shim-ready"), b"")?;
        return block(&cwd.join("shim.fifo"));
    }
    let mut input = Vec::new();
    io::stdin().lock().take(READ_LIMIT as u64).read_to_end(&mut input)?;
    if shim_dir.join("capture-enabled").exists() {
        fs::write(plugin_dir.join("captured-input.txt"), &input)?;
    }
    fs::write(plugin_dir.join("shim-ready"), b"")?;
    if mode.trim() == "output" {
        write_output(&input)
    } else {
        block(&cwd.join("shim.fifo"))
    }
}

fn write_output(input: &[u8]) -> io::Result<()> {
    let mut data = input.to_vec();
    if let Some(index) = data
        .windows(ORIGINAL_MARKER.len())
        .position(|window| window == ORIGINAL_MARKER)
    {
        data.splice(
            index..index + ORIGINAL_MARKER.len(),
            FORMATTED_MARKER.iter().copied(),
        );
    }
    let written = data.len().min(TARGET_OUTPUT_BYTES);
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    stdout.write_all(&data[..written])?;
    let mut remaining = TARGET_OUTPUT_BYTES.saturating_sub(written);
    let chunk = vec![b' '; OUTPUT_CHUNK];
    while remaining > 0 {
        let count = remaining.min(OUTPUT_CHUNK);
        stdout.write_all(&chunk[..count])?;
        remaining -= count;
    }
    stdout.flush()
}

fn block(path: &Path) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut byte = [0u8; 1];
    let _ = file.read(&mut byte)?;
    Ok(())
}
"#;

static SHIM_BINARY: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn install(app: &IsolatedApp, workspace: &Path, capture: bool) -> Result<PathBuf> {
    let dir = fixture::shim_dir(app);
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    fixture::write_mode(workspace, SLOW_MODE)?;
    fixture::create_fifo(&fixture::fifo_path(workspace))?;
    let capture_path = fixture::capture_path(app);
    let _ = fs::remove_file(&capture_path);
    let _ = fs::remove_file(ready_path(script_path(&dir).as_path()));
    let marker = dir.join(CAPTURE_MARKER);
    if capture {
        fs::write(&marker, b"1")?;
    } else {
        let _ = fs::remove_file(&marker);
    }
    let binary = compiled_shim()?;
    let path = script_path(&dir);
    fs::copy(&binary, &path)
        .with_context(|| format!("failed to install shim at {}", path.display()))?;
    fixture::make_executable(&path)?;
    Ok(dir)
}

fn compiled_shim() -> Result<PathBuf> {
    let mut slot = SHIM_BINARY
        .lock()
        .map_err(|_| anyhow::anyhow!("formatter shim binary lock poisoned"))?;
    if let Some(path) = slot.as_ref() {
        return Ok(path.clone());
    }
    let dir = env::temp_dir().join(format!("kawi-formatter-shim-{}", process::id()));
    fs::create_dir_all(&dir)?;
    let source = dir.join("shim.rs");
    let binary = dir.join(SHIM_NAME);
    fs::write(&source, SHIM_SOURCE)?;
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let output = Command::new(rustc)
        .args(["--edition=2021", "-O"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .stdin(Stdio::null())
        .output()
        .context("failed to run rustc for the formatter shim")?;
    ensure!(
        output.status.success(),
        "failed to compile formatter shim\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    *slot = Some(binary.clone());
    Ok(binary)
}

pub fn script_path(dir: &Path) -> PathBuf {
    dir.join(SHIM_NAME)
}

pub fn ready_path(script: &Path) -> PathBuf {
    script.parent().and_then(Path::parent).map_or_else(
        || PathBuf::from(READY_NAME),
        |plugin| plugin.join(READY_NAME),
    )
}

pub fn clear_ready(script: &Path) -> Result<()> {
    let path = ready_path(script);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("failed to remove {}", path.display())),
    }
}

pub fn wait_ready(script: &Path, timeout: Duration) -> Result<()> {
    let path = ready_path(script);
    let deadline = Instant::now() + timeout;
    loop {
        if path.exists() {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "formatter shim did not finish reading stdin; missing {}",
            path.display()
        );
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn open_fifo(workspace: &Path) -> Result<fs::File> {
    let path = fixture::fifo_path(workspace);
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))
}

pub fn set_mode(workspace: &Path, mode: &str) -> Result<()> {
    fixture::write_mode(workspace, mode)
}

pub fn wait_started(script: &Path, previous: &[u32], timeout: Duration) -> Result<u32> {
    let deadline = Instant::now() + timeout;
    loop {
        let pids = running_pids(script);
        if let Some(pid) = pids.iter().copied().find(|pid| !previous.contains(pid)) {
            return Ok(pid);
        }
        ensure!(
            Instant::now() < deadline,
            "formatter shim did not start within {timeout:?}; running pids {pids:?}"
        );
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn wait_dead(since: Instant, pid: u32, timeout: Duration) -> Result<Duration> {
    let deadline = Instant::now() + timeout;
    loop {
        if !is_alive(pid) {
            return Ok(Instant::now().saturating_duration_since(since));
        }
        ensure!(
            Instant::now() < deadline,
            "formatter shim pid {pid} stayed alive for {timeout:?}"
        );
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn wait_none(script: &Path, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        let pids = running_pids(script);
        if pids.is_empty() {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "formatter shim pids {pids:?} survived for {timeout:?}"
        );
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn ensure_clear(script: &Path) -> Result<()> {
    let pids = running_pids(script);
    ensure!(pids.is_empty(), "leftover formatter shim pids {pids:?}");
    Ok(())
}

pub fn running_pids(script: &Path) -> Vec<u32> {
    let needle = script.as_os_str().as_bytes();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| is_alive(*pid))
        .filter(|pid| command_line_matches(*pid, needle))
        .collect::<Vec<_>>();
    pids.sort_unstable();
    pids
}

fn command_line_matches(pid: u32, needle: &[u8]) -> bool {
    let path = format!("/proc/{pid}/cmdline");
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.split(|byte| *byte == 0).any(|argument| {
        argument
            .windows(needle.len())
            .any(|window| window == needle)
    })
}

pub fn is_alive(pid: u32) -> bool {
    let path = format!("/proc/{pid}/stat");
    let Ok(stat) = fs::read_to_string(path) else {
        return false;
    };
    let Some(close) = stat.rfind(')') else {
        return false;
    };
    let Some(state) = stat.get(close + 2..).and_then(|rest| rest.chars().next()) else {
        return false;
    };
    !matches!(state, 'Z' | 'X' | 'x')
}

pub fn observe_no_timeout(session: &mut Session, until: Instant) -> Result<()> {
    while let Some(frame) = session.receive_until(until)? {
        ensure!(
            !frame.contains(fixture::TIMEOUT_MESSAGE),
            "unexpected formatter timeout after job ended\n{}",
            frame.screen_text()
        );
    }
    Ok(())
}
