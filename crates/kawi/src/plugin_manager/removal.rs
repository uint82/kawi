use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use toml_edit::DocumentMut;

use crate::persist::write_private_atomically;

const REMOVAL_PREFIX: &str = ".kawi-remove-";
static NEXT_REMOVAL: AtomicU64 = AtomicU64::new(1);

pub(crate) struct RemovalPaths {
    pub(crate) code: PathBuf,
    pub(crate) lock: PathBuf,
    pub(crate) settings: PathBuf,
    pub(crate) data: PathBuf,
}

pub(crate) struct RemovalStage {
    entries: Vec<StagedEntry>,
}

struct StagedEntry {
    original: PathBuf,
    staged: PathBuf,
}

pub(crate) struct SettingsEdit {
    path: PathBuf,
    before: Option<Vec<u8>>,
    changed: bool,
}

impl RemovalPaths {
    pub(crate) fn new(
        name: &str,
        installed: &Path,
        data_root: &Path,
        lock: &Path,
        settings: &Path,
    ) -> Result<Self, String> {
        if !is_plugin_name(name) {
            return Err(format!("invalid plugin name: {name}"));
        }
        Ok(Self {
            code: installed.join(name),
            lock: lock.to_path_buf(),
            settings: settings.to_path_buf(),
            data: data_root.join(name),
        })
    }
}

impl RemovalStage {
    pub(crate) fn create(paths: &RemovalPaths, name: &str) -> Result<Self, String> {
        let mut stage = Self {
            entries: Vec::new(),
        };
        stage.stage_one(&paths.code, name)?;
        if let Err(error) = stage.stage_one(&paths.data, name) {
            let rollback = stage.restore();
            return Err(rollback_error(error, rollback));
        }
        Ok(stage)
    }

    fn stage_one(&mut self, original: &Path, name: &str) -> Result<(), String> {
        match fs::symlink_metadata(original) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("cannot inspect {}: {error}", original.display())),
        }
        let parent = original
            .parent()
            .ok_or_else(|| format!("{} has no parent", original.display()))?;
        let staged = stage_path(parent, name);
        if let Err(error) = fs::rename(original, &staged) {
            return Err(format!("cannot stage {}: {error}", original.display()));
        }
        self.entries.push(StagedEntry {
            original: original.to_path_buf(),
            staged,
        });
        Ok(())
    }

    pub(crate) fn restore(self) -> Result<(), String> {
        let mut failures = Vec::new();
        for entry in self.entries.into_iter().rev() {
            if let Err(error) = fs::rename(&entry.staged, &entry.original) {
                failures.push(format!(
                    "cannot restore {}: {error}",
                    entry.original.display()
                ));
            }
        }
        failure_message(failures)
    }

    pub(crate) fn cleanup(self) -> Result<(), String> {
        let mut failures = Vec::new();
        for entry in self.entries {
            if let Err(error) = remove_path(&entry.staged) {
                failures.push(format!(
                    "{} remains at {}: {error}",
                    entry.original.display(),
                    entry.staged.display()
                ));
            }
        }
        failure_message(failures)
    }
}

impl SettingsEdit {
    pub(crate) fn remove_plugin(path: &Path, name: &str) -> Result<Self, String> {
        let before = read_optional(path)?;
        let Some(bytes) = before.as_ref() else {
            return Ok(Self::unchanged(path));
        };
        let text = std::str::from_utf8(bytes)
            .map_err(|error| format!("{}: invalid UTF-8: {error}", path.display()))?;
        let mut document = text.parse::<DocumentMut>().map_err(|error| {
            format!(
                "{}: cannot edit plugin settings: {}",
                path.display(),
                error.message()
            )
        })?;
        if document.remove(name).is_none() {
            return Ok(Self::unchanged(path));
        }
        write_private_atomically(path, document.to_string().as_bytes()).map_err(|error| {
            format!("{}: cannot write plugin settings: {error}", path.display())
        })?;
        Ok(Self {
            path: path.to_path_buf(),
            before: Some(bytes.to_vec()),
            changed: true,
        })
    }

    fn unchanged(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            before: None,
            changed: false,
        }
    }

    pub(crate) fn restore(self) -> Result<(), String> {
        if !self.changed {
            return Ok(());
        }
        match self.before {
            Some(bytes) => write_private_atomically(&self.path, &bytes).map_err(|error| {
                format!("{}: cannot restore settings: {error}", self.path.display())
            }),
            None => remove_path(&self.path).map_err(|error| {
                format!("{}: cannot restore settings: {error}", self.path.display())
            }),
        }
    }
}

pub(crate) fn rollback_removal(settings: SettingsEdit, stage: RemovalStage) -> Result<(), String> {
    let settings = settings.restore();
    let stage = stage.restore();
    match (settings, stage) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(error)) => Err(error),
        (Err(settings), Err(stage)) => Err(format!("{settings}; {stage}")),
    }
}

pub(crate) fn rollback_error(error: String, rollback: Result<(), String>) -> String {
    match rollback {
        Ok(()) => error,
        Err(rollback) => format!("{error}; rollback failed: {rollback}"),
    }
}

fn stage_path(parent: &Path, name: &str) -> PathBuf {
    let id = NEXT_REMOVAL.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        "{REMOVAL_PREFIX}{name}-{}-{id}",
        std::process::id()
    ))
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn remove_path(path: &Path) -> Result<(), std::io::Error> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn failure_message(failures: Vec<String>) -> Result<(), String> {
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn is_plugin_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kawi_removal_{}_{}_{}",
            std::process::id(),
            id,
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_paths_that_are_not_a_single_plugin_name() {
        let root = temp_dir("names");
        for name in ["", "..", "a/b", "../echo", "/echo"] {
            let error = RemovalPaths::new(
                name,
                &root.join("installed"),
                &root.join("data"),
                &root.join("plugins.lock"),
                &root.join("plugins.toml"),
            )
            .err()
            .unwrap_or_else(|| panic!("accepted {name:?}"));
            assert!(error.contains("invalid plugin name"), "{error}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_reports_staged_paths_that_remain() {
        let root = temp_dir("cleanup");
        let blocker = root.join("blocked");
        fs::write(&blocker, "file").unwrap();
        let original = root.join("code");
        let staged = blocker.join("staged");
        let stage = RemovalStage {
            entries: vec![StagedEntry {
                original: original.clone(),
                staged: staged.clone(),
            }],
        };

        let error = stage.cleanup().unwrap_err();

        assert!(error.contains(&original.display().to_string()), "{error}");
        assert!(error.contains(&staged.display().to_string()), "{error}");
        assert!(error.contains("remains at"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rollback_restores_staged_paths_when_settings_restore_fails() {
        let root = temp_dir("settings-failure");
        let original = root.join("code");
        let staged = stage_path(&root, "echo");
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("keep"), "code").unwrap();
        let blocked = root.join("blocked");
        fs::write(&blocked, "file").unwrap();
        let settings = SettingsEdit {
            path: blocked.join("settings.toml"),
            before: Some(b"old".to_vec()),
            changed: true,
        };
        let stage = RemovalStage {
            entries: vec![StagedEntry {
                original: original.clone(),
                staged,
            }],
        };

        let error = rollback_removal(settings, stage).unwrap_err();

        assert!(error.contains("restore settings"), "{error}");
        assert_eq!(fs::read_to_string(original.join("keep")).unwrap(), "code");
        fs::remove_dir_all(root).unwrap();
    }
}
