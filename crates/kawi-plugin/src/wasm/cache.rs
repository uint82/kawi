use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use wasmtime::component::Component;
use wasmtime::Engine;

use crate::component_reader::{read_component, MAX_COMPONENT_BYTES};

const CHECKSUM_BYTES: usize = 32;
const CHECKSUM_DOMAIN: &[u8] = b"kawi.wasm.cache.v1\0";
const CHECKSUM_KEY_SEPARATOR: &[u8] = b"\0";
const MAX_CACHE_ENTRY_BYTES: u64 = MAX_COMPONENT_BYTES + CHECKSUM_BYTES as u64;

static CACHE_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

pub(crate) fn set_dir(dir: PathBuf) {
    let _ = CACHE_DIR.set(Some(dir));
}

pub(crate) fn configured_dir() -> Option<&'static Path> {
    CACHE_DIR.get().and_then(|dir| dir.as_deref())
}

pub(crate) fn load(engine: &Engine, dir: &Path, hash: &str) -> Option<Component> {
    let path = component_path(dir, hash);
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let bytes = read_component(&path, MAX_CACHE_ENTRY_BYTES).ok();
    if let Some(component) = bytes
        .as_deref()
        .and_then(|bytes| deserialize_verified(engine, hash, bytes))
    {
        return Some(component);
    }
    let _ = fs::remove_file(&path);
    None
}

pub(crate) fn store(dir: &Path, hash: &str, component: &Component) -> Result<(), String> {
    let bytes = component
        .serialize()
        .map_err(|error| format!("serialize component: {error}"))?;
    let checksum = entry_checksum(hash, &bytes);
    prepare_directory(dir)?;
    let target = component_path(dir, hash);
    let temporary = temporary_path(dir, hash);
    let result =
        write_private(&temporary, &checksum, &bytes).and_then(|_| fs::rename(&temporary, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|error| format!("store component: {error}"))
}

fn deserialize_verified(engine: &Engine, hash: &str, bytes: &[u8]) -> Option<Component> {
    let payload = verified_payload(hash, bytes)?;
    // SAFETY: the payload matches the checksum bound to this cache key, and
    // cache entries stay in the current user's private directory.
    unsafe { Component::deserialize(engine, payload) }.ok()
}

fn verified_payload<'a>(hash: &str, bytes: &'a [u8]) -> Option<&'a [u8]> {
    let (checksum, payload) = bytes.split_at_checked(CHECKSUM_BYTES)?;
    let expected = entry_checksum(hash, payload);
    (checksum == expected.as_slice()).then_some(payload)
}

fn entry_checksum(hash: &str, bytes: &[u8]) -> [u8; CHECKSUM_BYTES] {
    let mut digest = Sha256::new();
    digest.update(CHECKSUM_DOMAIN);
    digest.update(hash.as_bytes());
    digest.update(CHECKSUM_KEY_SEPARATOR);
    digest.update(bytes);
    digest.finalize().into()
}

pub(crate) fn component_path(dir: &Path, hash: &str) -> PathBuf {
    let name = hash.strip_prefix("sha256:").unwrap_or(hash);
    dir.join(format!("{name}.cwasm"))
}

fn temporary_path(dir: &Path, hash: &str) -> PathBuf {
    let name = hash.strip_prefix("sha256:").unwrap_or(hash);
    let counter = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), counter))
}

fn prepare_directory(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| format!("create cache directory: {error}"))?;
    set_private_permissions(dir)
}

fn write_private(path: &Path, checksum: &[u8], bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    set_private_file_permissions(&file)?;
    file.write_all(checksum)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(unix)]
fn set_private_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("set cache permissions: {error}"))
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(file: &std::fs::File) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_file: &std::fs::File) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests;
