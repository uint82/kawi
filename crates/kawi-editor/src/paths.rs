use std::path::{Component, Path, PathBuf};

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

pub fn absolute(path: &str, cwd: &Path) -> PathBuf {
    let joined = if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        cwd.join(path)
    };
    normalize(&joined)
}

pub fn same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

pub fn shorten(path: &Path, cwd: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(rest) if !rest.as_os_str().is_empty() => rest.to_string_lossy().into_owned(),
        _ => path.to_string_lossy().into_owned(),
    }
}

pub fn shorten_home(path: &str) -> String {
    match home_dir() {
        Some(home) => shorten_with_home(&home, path),
        None => path.to_string(),
    }
}

fn shorten_with_home(home: &Path, path: &str) -> String {
    if home.as_os_str().is_empty() {
        return path.to_string();
    }
    match Path::new(path).strip_prefix(home) {
        Ok(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.to_string(),
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn cwd() -> PathBuf {
        PathBuf::from("/tmp/kawi/paths")
    }

    #[test]
    fn absolute_joins_relative_paths() {
        assert_eq!(absolute("a.txt", &cwd()), cwd().join("a.txt"));
        assert_eq!(absolute("sub/a.txt", &cwd()), cwd().join("sub/a.txt"));
    }

    #[test]
    fn absolute_normalizes_dot_segments() {
        assert_eq!(absolute("./a.txt", &cwd()), cwd().join("a.txt"));
        assert_eq!(
            absolute("../b.txt", &cwd()),
            PathBuf::from("/tmp/kawi/b.txt")
        );
        assert_eq!(absolute("sub/../a.txt", &cwd()), cwd().join("a.txt"));
    }

    #[test]
    fn absolute_keeps_absolute_input() {
        assert_eq!(absolute("/etc/hosts", &cwd()), PathBuf::from("/etc/hosts"));
        assert_eq!(
            absolute("/etc/./hosts", &cwd()),
            PathBuf::from("/etc/hosts")
        );
    }

    #[test]
    fn same_file_resolves_aliases() {
        assert!(same_file(Path::new("/tmp/./a"), Path::new("/tmp/a")));
        assert!(!same_file(Path::new("/tmp/a"), Path::new("/tmp/b")));
    }

    #[test]
    fn shorten_strips_the_cwd_prefix() {
        let path = cwd().join("sub/a.txt");
        assert_eq!(shorten(&path, &cwd()), "sub/a.txt");
    }

    #[test]
    fn shorten_keeps_paths_outside_the_cwd() {
        assert_eq!(shorten(Path::new("/etc/hosts"), &cwd()), "/etc/hosts");
        assert_eq!(
            shorten(Path::new("/tmp/other.txt"), &cwd()),
            "/tmp/other.txt"
        );
    }

    #[test]
    fn shorten_home_replaces_the_home_prefix() {
        assert_eq!(
            shorten_with_home(Path::new("/home/user"), "/home/user/x"),
            "~/x"
        );
    }

    #[test]
    fn shorten_home_keeps_the_home_directory_itself() {
        assert_eq!(
            shorten_with_home(Path::new("/home/user"), "/home/user"),
            "/home/user"
        );
    }

    #[test]
    fn shorten_home_needs_a_component_boundary() {
        assert_eq!(
            shorten_with_home(Path::new("/home/user"), "/home/userx/x"),
            "/home/userx/x"
        );
    }

    #[test]
    fn shorten_home_ignores_an_empty_home() {
        assert_eq!(
            shorten_with_home(Path::new(""), "/home/user/x"),
            "/home/user/x"
        );
    }

    #[test]
    fn shorten_home_keeps_relative_paths() {
        assert_eq!(shorten_with_home(Path::new("/home/user"), "x.txt"), "x.txt");
    }
}
