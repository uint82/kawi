pub const SHIM_SOURCE: &str = r#"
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
