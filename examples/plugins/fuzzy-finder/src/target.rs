//! Turn a listed path into the path passed to `editor.buffers.write.open`.
//!
//! This is deliberately syntax-only. The host expands `$WORKSPACE`, resolves
//! parents and symlinks, and enforces the declared scope. Doing any of that
//! here would duplicate host policy and could expand a literal filename.

pub const WORKSPACE_PREFIX: &str = "$WORKSPACE/";

/// Absolute only by shape: leading `/`, drive letter plus separator, or a
/// UNC-style double separator. Single-backslash rooted paths are relative.
pub fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.first() == Some(&b'/') {
        return true;
    }
    if bytes.first() == Some(&b'\\') && bytes.get(1) == Some(&b'\\') {
        return true;
    }
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\')
}

/// Prefix relative paths with the host workspace variable exactly once.
/// Existing `$` sequences stay literal because the host does not re-expand
/// the suffix after replacing the prefix.
pub fn open_path(path: &str) -> String {
    if is_absolute(path) {
        return path.to_string();
    }
    let mut target = String::with_capacity(WORKSPACE_PREFIX.len() + path.len());
    target.push_str(WORKSPACE_PREFIX);
    target.push_str(path);
    target
}

#[cfg(test)]
mod tests {
    use super::{is_absolute, open_path, WORKSPACE_PREFIX};

    #[test]
    fn passes_unix_absolute_paths_unchanged() {
        assert!(is_absolute("/etc/hosts"));
        assert_eq!(open_path("/etc/hosts"), "/etc/hosts");
        assert!(is_absolute("/"));
    }

    #[test]
    fn passes_drive_absolute_paths_unchanged() {
        assert!(is_absolute("C:\\Users\\name\\file.txt"));
        assert!(is_absolute("c:/workspace/file.txt"));
        assert_eq!(open_path("D:\\file.txt"), "D:\\file.txt");
    }

    #[test]
    fn drive_relative_paths_stay_inside_the_workspace() {
        assert!(!is_absolute("C:file.txt"));
        assert_eq!(open_path("C:file.txt"), "$WORKSPACE/C:file.txt");
        assert!(!is_absolute("C:"));
        assert_eq!(open_path("C:"), "$WORKSPACE/C:");
        assert!(!is_absolute("1:/file"));
        assert!(!is_absolute("\u{c9}:/file"));
    }

    #[test]
    fn passes_unc_and_double_slash_paths_unchanged() {
        assert!(is_absolute("\\\\server\\share\\file"));
        assert!(is_absolute("//server/share/file"));
        assert_eq!(
            open_path("\\\\server\\share\\file"),
            "\\\\server\\share\\file"
        );
        assert_eq!(open_path("//server/share/file"), "//server/share/file");
    }

    #[test]
    fn rooted_without_a_leading_slash_stays_relative() {
        assert!(!is_absolute("\\rooted"));
        assert_eq!(open_path("\\rooted"), "$WORKSPACE/\\rooted");
    }

    #[test]
    fn dotted_paths_stay_relative_and_only_prefix_once() {
        assert_eq!(open_path("./src/main.rs"), "$WORKSPACE/./src/main.rs");
        assert_eq!(open_path("../other/file"), "$WORKSPACE/../other/file");
        assert_eq!(open_path("."), "$WORKSPACE/.");
    }

    #[test]
    fn unusual_names_are_not_expanded_or_shell_interpreted() {
        let names = [
            "$HOME/file",
            "$WORKSPACE/file",
            "$(touch pwned)",
            "~/.config/file",
            "a b\tfile\nname",
            "quote'\"file",
            "back\\slash",
        ];
        for name in names {
            assert_eq!(
                open_path(name),
                format!("{WORKSPACE_PREFIX}{name}"),
                "{name}"
            );
        }
    }

    #[test]
    fn foreign_absolute_paths_are_left_for_host_scope_checks() {
        assert_eq!(open_path("/tmp/outside"), "/tmp/outside");
        assert_eq!(open_path("Z:\\outside"), "Z:\\outside");
        assert_eq!(
            open_path("\\\\server\\share\\outside"),
            "\\\\server\\share\\outside"
        );
    }

    #[test]
    fn empty_input_only_gets_the_workspace_prefix() {
        assert_eq!(open_path(""), WORKSPACE_PREFIX);
    }
}
