use crate::limits::MAX_PATH_BYTES;

pub fn normalize_absolute(path: &str) -> Option<String> {
    if !is_usable_path(path) || !path.starts_with('/') {
        return None;
    }
    Some(normalize_absolute_unchecked(path))
}

pub fn is_usable_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains('\0')
        && !path.contains('\u{fffd}')
}

pub fn strictly_below(root: &str, path: &str) -> Option<String> {
    let root = normalize_absolute(root)?;
    let path = normalize_absolute(path)?;
    if root == "/" {
        return strip_prefix(&path, "/");
    }
    let prefix = format!("{root}/");
    strip_prefix(&path, &prefix)
}

pub fn resolve_against(root: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return normalize_absolute(path);
    }
    let joined = if root == "/" {
        format!("/{path}")
    } else {
        format!("{root}/{path}")
    };
    normalize_absolute(&joined)
}

fn strip_prefix(path: &str, prefix: &str) -> Option<String> {
    let relative = path.strip_prefix(prefix)?;
    if relative.is_empty() {
        None
    } else {
        Some(relative.to_string())
    }
}

fn normalize_absolute_unchecked(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_absolute, resolve_against, strictly_below};

    #[test]
    fn normalizes_repeated_dots_and_parent_components_lexically() {
        assert_eq!(
            normalize_absolute("//repo//src/./lib/../main.rs"),
            Some("/repo/src/main.rs".to_string())
        );
        assert_eq!(normalize_absolute("/../../x"), Some("/x".to_string()));
        assert_eq!(normalize_absolute("/"), Some("/".to_string()));
        assert_eq!(normalize_absolute("relative"), None);
    }

    #[test]
    fn rejects_nul_replacement_and_overlong_absolute_paths() {
        assert_eq!(normalize_absolute("/x\0y"), None);
        assert_eq!(normalize_absolute("/x\u{fffd}y"), None);
        assert_eq!(
            normalize_absolute(&format!("/{}", "a".repeat(40_000))),
            None
        );
    }

    #[test]
    fn relative_paths_must_be_strictly_inside_the_root() {
        assert_eq!(
            strictly_below("/repo", "/repo/src/main.rs"),
            Some("src/main.rs".to_string())
        );
        assert_eq!(strictly_below("/repo", "/repo"), None);
        assert_eq!(strictly_below("/repo", "/repository/a"), None);
        assert_eq!(strictly_below("/repo", "/other/a"), None);
        assert_eq!(
            strictly_below("/", "/src/main.rs"),
            Some("src/main.rs".to_string())
        );
        assert_eq!(strictly_below("/", "/"), None);
    }

    #[test]
    fn resolves_common_git_directory_against_root() {
        assert_eq!(
            resolve_against("/repo", ".git"),
            Some("/repo/.git".to_string())
        );
        assert_eq!(
            resolve_against("/repo", "/repo/.git"),
            Some("/repo/.git".to_string())
        );
        assert!(normalize_absolute("/repo/./.git") == normalize_absolute("/repo/.git"));
        assert!(normalize_absolute("relative").is_none());
    }
}
