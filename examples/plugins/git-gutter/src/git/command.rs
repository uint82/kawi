use kawi_plugin_sdk::process_jobs::OpenParams;

use crate::limits::{
    MAX_ARGUMENTS, MAX_ARGUMENT_BYTES, MAX_CAT_FILE_SIZE_BYTES, MAX_METADATA_BYTES, MAX_PATH_BYTES,
    MAX_TEXT_BYTES,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub args: Vec<String>,
    pub stdout_limit: usize,
}

impl CommandSpec {
    pub fn is_well_formed(&self) -> bool {
        self.args.len() < MAX_ARGUMENTS
            && self.args.iter().all(|arg| arg.len() <= MAX_ARGUMENT_BYTES)
    }

    pub fn to_open_params(&self, workspace: &str) -> OpenParams {
        OpenParams {
            command: "git".to_string(),
            args: self.args.clone(),
            cwd: Some(workspace.to_string()),
            env: environment_overlay(),
            stdin: kawi_plugin_sdk::process_jobs::StdinMode::Null,
        }
    }
}

pub fn rev_parse() -> CommandSpec {
    command(
        &[
            "--no-optional-locks",
            "--literal-pathspecs",
            "rev-parse",
            "--show-toplevel",
            "--show-prefix",
            "--absolute-git-dir",
            "--git-common-dir",
        ],
        MAX_METADATA_BYTES,
    )
}

pub fn index(path: &str) -> Option<CommandSpec> {
    checked_path(path)?;
    Some(command(
        &[
            "--no-optional-locks",
            "--literal-pathspecs",
            "ls-files",
            "-s",
            "-z",
            "--full-name",
            "--",
            path,
        ],
        MAX_METADATA_BYTES,
    ))
}

pub fn untracked(path: &str) -> Option<CommandSpec> {
    checked_path(path)?;
    Some(command(
        &[
            "--no-optional-locks",
            "--literal-pathspecs",
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
            "--",
            path,
        ],
        MAX_METADATA_BYTES,
    ))
}

pub fn blob_size(hash: &str) -> Option<CommandSpec> {
    checked_hash(hash)?;
    Some(command(
        &["--no-optional-locks", "cat-file", "-s", hash],
        MAX_CAT_FILE_SIZE_BYTES,
    ))
}

pub fn blob(hash: &str) -> Option<CommandSpec> {
    checked_hash(hash)?;
    Some(command(
        &["--no-optional-locks", "cat-file", "blob", hash],
        MAX_TEXT_BYTES,
    ))
}

fn checked_path(path: &str) -> Option<()> {
    (path.len() <= MAX_PATH_BYTES
        && path.len() < MAX_ARGUMENT_BYTES
        && !path.contains('\0')
        && !path.contains('\u{fffd}'))
    .then_some(())
}

fn checked_hash(hash: &str) -> Option<()> {
    let valid_length = hash.len() == 40 || hash.len() == 64;
    (valid_length
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()))
    .then_some(())
}

fn command(args: &[&str], stdout_limit: usize) -> CommandSpec {
    CommandSpec {
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        stdout_limit,
    }
}

fn environment_overlay() -> Vec<(String, String)> {
    vec![
        ("LC_ALL".to_string(), "C".to_string()),
        ("LANG".to_string(), "C".to_string()),
        ("GIT_OPTIONAL_LOCKS".to_string(), "0".to_string()),
        ("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()),
        ("GIT_NO_LAZY_FETCH".to_string(), "1".to_string()),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::{blob, blob_size, index, rev_parse, untracked};

    #[test]
    fn commands_use_read_only_plumbing_and_bounded_stdout() {
        let rev = rev_parse();
        assert_eq!(rev.args[0], "--no-optional-locks");
        assert_eq!(rev.args[2], "rev-parse");
        assert!(index("src/main.rs")
            .unwrap()
            .args
            .contains(&"-z".to_string()));
        assert!(untracked("src/main.rs")
            .unwrap()
            .args
            .contains(&"--others".to_string()));
    }

    #[test]
    fn environment_ignores_user_and_system_git_configuration() {
        let params = rev_parse().to_open_params("$WORKSPACE");
        assert!(params
            .env
            .contains(&("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string())));
        assert!(params
            .env
            .contains(&("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string())));
    }

    #[test]
    fn hashes_must_be_lowercase_sha1_or_sha256() {
        assert!(blob(&"a".repeat(40)).is_some());
        assert!(blob_size(&"0".repeat(64)).is_some());
        assert!(blob(&"A".repeat(40)).is_none());
        assert!(blob("abc").is_none());
    }

    #[test]
    fn paths_with_nul_or_replacement_are_rejected_before_spawning() {
        assert!(index("a\0b").is_none());
        assert!(index("a\u{fffd}b").is_none());
        assert!(untracked("a\u{fffd}b").is_none());
    }
}
