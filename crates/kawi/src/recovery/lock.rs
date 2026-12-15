use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use anyhow::{Context, Result};

const LOCK_NAME: &str = "owner.lock";

#[derive(Debug)]
pub(crate) enum LockState {
    Acquired(Lock),
    Busy(u32),
}

#[derive(Debug)]
pub(crate) struct Lock {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}

impl Lock {
    pub(crate) fn release(&mut self) {
        if !self.owned {
            return;
        }
        self.owned = false;
        let _ = remove_lock(&self.path);
        self.file.take();
    }

    pub(crate) fn keep(&mut self) {
        self.owned = false;
        if let Some(file) = self.file.take() {
            // The lock lives exactly as long as the descriptor does.
            std::mem::forget(file);
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        self.release();
    }
}

pub(crate) fn acquire(directory: &Path) -> Result<LockState> {
    let path = directory.join(LOCK_NAME);
    for _ in 0..3 {
        let mut file = open(&path)?;
        if !try_lock(&file)? {
            return Ok(LockState::Busy(read_owner(&path)?.unwrap_or_default()));
        }
        if !is_current(&file, &path) {
            // A previous owner unlinked the file between our open and lock.
            continue;
        }
        write_owner(&mut file)?;
        return Ok(LockState::Acquired(Lock {
            path,
            file: Some(file),
            owned: true,
        }));
    }
    anyhow::bail!("could not acquire the workspace recovery lock")
}

fn open(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true);
    apply_mode(&mut options);
    options
        .open(path)
        .with_context(|| format!("open {}", path.display()))
}

fn try_lock(file: &File) -> Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).context("lock the workspace recovery lock")
        }
    }
}

fn write_owner(file: &mut File) -> Result<()> {
    file.set_len(0).context("truncate the recovery lock")?;
    writeln!(file, "{}", std::process::id()).context("write the recovery lock")?;
    file.sync_all().context("sync the recovery lock")
}

// The pid is only a label for the busy message; ownership comes from the
// OS lock, so a stale or empty label must not decide anything.
#[cfg(unix)]
fn is_current(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(locked), Ok(linked)) => locked.dev() == linked.dev() && locked.ino() == linked.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_current(_file: &File, _path: &Path) -> bool {
    true
}

fn read_owner(path: &Path) -> Result<Option<u32>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.trim().parse().ok()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

fn remove_lock(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("remove {}", path.display())),
    }
}

#[cfg(unix)]
fn apply_mode(options: &mut OpenOptions) {
    options.mode(0o600);
}

#[cfg(not(unix))]
fn apply_mode(_options: &mut OpenOptions) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kawi_recovery_lock_{}_{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn acquired(state: LockState) -> Lock {
        match state {
            LockState::Acquired(lock) => lock,
            LockState::Busy(pid) => panic!("unexpected busy lock for {pid}"),
        }
    }

    #[test]
    fn live_locks_are_reported_busy() {
        let dir = temp_dir("busy");
        let lock = acquired(acquire(&dir).unwrap());
        match acquire(&dir).unwrap() {
            LockState::Busy(pid) => assert_eq!(pid, std::process::id()),
            LockState::Acquired(_) => panic!("expected a busy lock"),
        }
        drop(lock);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn released_locks_can_be_reacquired() {
        let dir = temp_dir("release");
        let mut lock = acquired(acquire(&dir).unwrap());
        lock.release();
        drop(acquired(acquire(&dir).unwrap()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dead_locks_are_replaced() {
        let dir = temp_dir("dead");
        fs::write(dir.join(LOCK_NAME), "0\n").unwrap();
        drop(acquired(acquire(&dir).unwrap()));
        assert!(!dir.join(LOCK_NAME).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kept_locks_survive_drop() {
        let dir = temp_dir("kept");
        let mut lock = acquired(acquire(&dir).unwrap());
        lock.keep();
        drop(lock);
        assert!(dir.join(LOCK_NAME).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unlabeled_lock_is_busy_not_stale() {
        let dir = temp_dir("unlabeled");
        let path = dir.join(LOCK_NAME);
        let holder = open(&path).unwrap();
        assert!(try_lock(&holder).unwrap());
        match acquire(&dir).unwrap() {
            LockState::Busy(_) => {}
            LockState::Acquired(_) => panic!("expected a busy lock"),
        }
        drop(holder);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lock_file_still_on_disk_is_current() {
        let dir = temp_dir("current");
        let path = dir.join(LOCK_NAME);
        let file = open(&path).unwrap();
        assert!(is_current(&file, &path));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lock_file_replaced_on_disk_is_not_current() {
        let dir = temp_dir("replaced");
        let path = dir.join(LOCK_NAME);
        let file = open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let _replacement = open(&path).unwrap();
        assert!(!is_current(&file, &path));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lock_files_are_private() {
        let dir = temp_dir("permissions");
        let lock = acquired(acquire(&dir).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(LOCK_NAME))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        drop(lock);
        fs::remove_dir_all(dir).unwrap();
    }
}
