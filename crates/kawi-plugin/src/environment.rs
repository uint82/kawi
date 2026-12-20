use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostEnvironment {
    pub workspace: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub plugin_data: Option<PathBuf>,
}

impl HostEnvironment {
    pub fn from_paths(workspace: Option<PathBuf>, config: Option<PathBuf>) -> Self {
        Self {
            workspace,
            config,
            home: std::env::var_os("HOME").map(PathBuf::from),
            plugin_data: None,
        }
    }

    pub fn with_plugin_data(mut self, plugin_data: Option<PathBuf>) -> Self {
        self.plugin_data = plugin_data;
        self
    }

    pub fn resolve_path(&self, raw: &str, plugin_dir: &Path) -> Option<PathBuf> {
        expand_path(raw, plugin_dir, self)
    }

    pub fn ensure_plugin_data(&self) -> Result<PathBuf, std::io::Error> {
        let Some(root) = &self.plugin_data else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "plugin data root is unavailable",
            ));
        };
        create_private_dir(root)?;
        Ok(root.clone())
    }
}

pub(crate) const WORKSPACE_VAR: &str = "WORKSPACE";
pub(crate) const PLUGIN_DIR_VAR: &str = "PLUGIN_DIR";
pub(crate) const CONFIG_VAR: &str = "CONFIG";
pub(crate) const HOME_VAR: &str = "HOME";
pub(crate) const PLUGIN_DATA_VAR: &str = "PLUGIN_DATA";

pub(crate) fn is_path_variable(name: &str) -> bool {
    matches!(
        name,
        WORKSPACE_VAR | PLUGIN_DIR_VAR | CONFIG_VAR | HOME_VAR | PLUGIN_DATA_VAR
    )
}

pub(crate) fn uses_plugin_data(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix('$') else {
        return false;
    };
    let name = rest.split('/').next().unwrap_or_default();
    name == PLUGIN_DATA_VAR
}

pub(crate) fn plugin_data_contains(
    raw: &str,
    expanded: &Path,
    environment: &HostEnvironment,
) -> bool {
    if !uses_plugin_data(raw) {
        return true;
    }
    let Some(root) = &environment.plugin_data else {
        return false;
    };
    let (Ok(root), Ok(path)) = (std::fs::canonicalize(root), std::fs::canonicalize(expanded))
    else {
        return true;
    };
    path.starts_with(root)
}

fn create_private_dir(root: &Path) -> Result<(), std::io::Error> {
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::create_dir(root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if !std::fs::symlink_metadata(root)?.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "plugin data root is not a directory",
                ));
            }
        }
        Err(error) => return Err(error),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(crate) fn expand_path(
    raw: &str,
    plugin_dir: &Path,
    environment: &HostEnvironment,
) -> Option<PathBuf> {
    let Some(rest) = raw.strip_prefix('$') else {
        return Some(PathBuf::from(raw));
    };
    let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));
    let root = match name {
        WORKSPACE_VAR => environment.workspace.as_deref()?,
        PLUGIN_DIR_VAR => plugin_dir,
        CONFIG_VAR => environment.config.as_deref()?,
        HOME_VAR => environment.home.as_deref()?,
        PLUGIN_DATA_VAR => environment.plugin_data.as_deref()?,
        _ => return None,
    };
    Some(root.join(rest.trim_start_matches('/')))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp_root(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "kawi_environment_{}_{}_{}",
            std::process::id(),
            id,
            name
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn expands_plugin_and_environment_paths() {
        let environment = HostEnvironment {
            workspace: Some(PathBuf::from("/work")),
            config: Some(PathBuf::from("/config")),
            home: Some(PathBuf::from("/home/user")),
            plugin_data: Some(PathBuf::from("/data/sample")),
        };
        let plugin_dir = Path::new("/plugins/sample");
        assert_eq!(
            expand_path("$WORKSPACE/src", plugin_dir, &environment),
            Some(PathBuf::from("/work/src"))
        );
        assert_eq!(
            expand_path("$PLUGIN_DIR/data", plugin_dir, &environment),
            Some(PathBuf::from("/plugins/sample/data"))
        );
        assert_eq!(
            expand_path("$CONFIG/kawi", plugin_dir, &environment),
            Some(PathBuf::from("/config/kawi"))
        );
        assert_eq!(
            expand_path("$HOME/.cache", plugin_dir, &environment),
            Some(PathBuf::from("/home/user/.cache"))
        );
        assert_eq!(
            expand_path("$PLUGIN_DATA/cache", plugin_dir, &environment),
            Some(PathBuf::from("/data/sample/cache"))
        );
    }

    #[test]
    fn ignores_variable_names_that_only_share_the_plugin_data_prefix() {
        assert!(uses_plugin_data("$PLUGIN_DATA/cache"));
        assert!(!uses_plugin_data("$PLUGIN_DATA_DIR/cache"));
        assert!(!uses_plugin_data("PLUGIN_DATA/cache"));
    }

    #[test]
    fn rejects_plugin_data_paths_when_no_data_root_is_configured() {
        let environment = HostEnvironment::default();
        assert!(!plugin_data_contains(
            "$PLUGIN_DATA/cache",
            Path::new("/tmp/cache"),
            &environment
        ));
    }

    #[test]
    fn contains_expanded_paths_inside_plugin_data() {
        let root = temp_root("contains");
        let data = root.join("data");
        std::fs::create_dir_all(data.join("cache")).unwrap();
        let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));
        let path = std::fs::canonicalize(data.join("cache")).unwrap();

        assert!(plugin_data_contains(
            "$PLUGIN_DATA/cache",
            &path,
            &environment
        ));
        assert!(plugin_data_contains(
            "$WORKSPACE/cache",
            &path,
            &environment
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_plugin_data_paths_through_parent_components_and_symlinks() {
        use std::os::unix::fs::symlink;

        let root = temp_root("escape");
        let data = root.join("data");
        let outside = root.join("outside");
        std::fs::create_dir_all(data.join("cache")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, data.join("link")).unwrap();
        let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));
        let parent = std::fs::canonicalize(
            environment
                .resolve_path("$PLUGIN_DATA/..", root.as_path())
                .unwrap(),
        )
        .unwrap();
        let linked = std::fs::canonicalize(data.join("link")).unwrap();

        assert!(!plugin_data_contains(
            "$PLUGIN_DATA/..",
            &parent,
            &environment
        ));
        assert!(!plugin_data_contains(
            "$PLUGIN_DATA/link",
            &linked,
            &environment
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn creates_the_plugin_data_root_with_private_permissions() {
        let root = temp_root("create");
        let data = root.join("state").join("echo");
        let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));

        assert_eq!(environment.ensure_plugin_data().unwrap(), data);
        assert!(data.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&data).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn tightens_existing_plugin_data_root_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let root = temp_root("tighten");
        let data = root.join("echo");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
        let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));

        environment.ensure_plugin_data().unwrap();

        let mode = std::fs::metadata(&data).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_plugin_data_roots_that_are_not_directories() {
        let root = temp_root("file");
        let file = root.join("echo");
        std::fs::write(&file, "not a directory").unwrap();
        let environment = HostEnvironment::default().with_plugin_data(Some(file.clone()));

        assert!(environment.ensure_plugin_data().is_err());
        assert!(file.is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_a_symlink_as_the_plugin_data_root() {
        use std::os::unix::fs::symlink;

        let root = temp_root("symlink-root");
        let target = root.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let data = root.join("echo");
        symlink(&target, &data).unwrap();
        let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));

        assert!(environment.ensure_plugin_data().is_err());
        assert!(data.is_symlink());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn leaves_plain_paths_and_reports_missing_variables() {
        let environment = HostEnvironment::default();
        let plugin_dir = Path::new("/plugins/sample");
        assert_eq!(
            expand_path("/tmp/example", plugin_dir, &environment),
            Some(PathBuf::from("/tmp/example"))
        );
        assert_eq!(
            expand_path("$WORKSPACE/src", plugin_dir, &environment),
            None
        );
        assert_eq!(
            expand_path("$WORKSPACE_SUFFIX/src", plugin_dir, &environment),
            None
        );
    }
}
