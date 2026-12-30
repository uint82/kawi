use crate::limits::{MAX_CAT_FILE_SIZE_BYTES, MAX_PATH_BYTES, MAX_TEXT_BYTES};
use crate::path::{is_usable_path, normalize_absolute, resolve_against, strictly_below};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub root: String,
    pub git_dir: String,
    pub common_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEntry {
    Empty,
    Tracked(String),
}

pub fn parse_repository(stdout: &str) -> Option<Repository> {
    if stdout.len() > MAX_PATH_BYTES * 4 || !stdout.ends_with('\n') {
        return None;
    }
    let mut records = stdout.split_terminator('\n');
    let root = records.next()?;
    let prefix = records.next()?;
    let git_dir = records.next()?;
    let common_dir = records.next()?;
    if records.next().is_some() || !prefix.is_empty() {
        return None;
    }
    let root = normalize_absolute(root)?;
    let git_dir = normalize_absolute(git_dir)?;
    let common = resolve_against(&root, common_dir)?;
    strictly_below(&root, &git_dir)?;
    strictly_below(&root, &common)?;
    Some(Repository {
        root: root.clone(),
        git_dir,
        common_dir: common,
    })
}

pub fn parse_index(stdout: &str, expected: &str) -> Option<IndexEntry> {
    let records = nul_records(stdout)?;
    if records.is_empty() {
        return Some(IndexEntry::Empty);
    }
    if records.len() != 1 {
        return None;
    }
    let (mode, hash, stage, path) = split_index_record(records[0])?;
    if path != expected || stage != "0" || !matches!(mode, "100644" | "100755") {
        return None;
    }
    if !is_valid_hash(hash) {
        return None;
    }
    Some(IndexEntry::Tracked(hash.to_string()))
}

pub fn parse_untracked(stdout: &str, expected: &str) -> bool {
    let Some(records) = nul_records(stdout) else {
        return false;
    };
    records.len() == 1 && records[0] == expected && is_usable_path(records[0])
}

pub fn parse_blob_size(stdout: &str) -> Option<usize> {
    if stdout.len() > MAX_CAT_FILE_SIZE_BYTES || !stdout.ends_with('\n') {
        return None;
    }
    let digits = &stdout[..stdout.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let size = digits.parse::<usize>().ok()?;
    (size <= MAX_TEXT_BYTES).then_some(size)
}

fn nul_records(stdout: &str) -> Option<Vec<&str>> {
    if stdout.is_empty() {
        return Some(Vec::new());
    }
    if !stdout.ends_with('\0') {
        return None;
    }
    Some(stdout[..stdout.len() - 1].split('\0').collect())
}

fn split_index_record(record: &str) -> Option<(&str, &str, &str, &str)> {
    let (metadata, path) = record.split_once('\t')?;
    let mut fields = metadata.split(' ');
    let mode = fields.next()?;
    let hash = fields.next()?;
    let stage = fields.next()?;
    if fields.next().is_some() {
        return None;
    }
    Some((mode, hash, stage, path))
}

fn is_valid_hash(hash: &str) -> bool {
    (hash.len() == 40 || hash.len() == 64)
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::{parse_blob_size, parse_index, parse_repository, parse_untracked, IndexEntry};

    #[test]
    fn repository_requires_exactly_four_records_and_an_empty_prefix() {
        let stdout = "/repo\n\n/repo/.git\n.git\n";
        let repo = parse_repository(stdout).unwrap();
        assert_eq!(repo.root, "/repo");
        assert_eq!(repo.git_dir, "/repo/.git");
        assert_eq!(repo.common_dir, "/repo/.git");
        assert!(parse_repository("/repo\nsub/\n/repo/.git\n.git\n").is_none());
        assert!(parse_repository("/repo\n\n/repo/.git\n.git").is_none());
    }

    #[test]
    fn repository_git_directories_must_be_strictly_below_root() {
        assert!(parse_repository("/repo\n\n/repo\n.git\n").is_none());
        assert!(parse_repository("/repo\n\n/other/.git\n.git\n").is_none());
        let nested = "/repo\n\n/repo/sub/.git\nsub/.git\n";
        assert!(parse_repository(nested).is_some());
        assert!(parse_repository("/repo\n\n/repo/.git\n/other\n").is_none());
    }

    #[test]
    fn index_accepts_only_one_exact_stage_zero_regular_file() {
        let hash = "a".repeat(40);
        let record = format!("100644 {hash} 0\tfile name\tx\0");
        assert_eq!(
            parse_index(&record, "file name\tx"),
            Some(IndexEntry::Tracked(hash.clone()))
        );
        assert_eq!(parse_index("", "a"), Some(IndexEntry::Empty));
        assert!(parse_index(&record, "other").is_none());
        assert!(parse_index(&format!("{record}{record}"), "file name\tx").is_none());
        assert!(parse_index(&format!("100755 {hash} 0\ta\0"), "a").is_some());
        assert!(parse_index(&format!("120000 {hash} 0\ta\0"), "a").is_none());
        assert!(parse_index(&format!("100644 {hash} 1\ta\0"), "a").is_none());
        assert!(parse_index(&format!("100644 {} 0\ta\0", "A".repeat(40)), "a").is_none());
    }

    #[test]
    fn untracked_requires_exactly_one_matching_nul_record() {
        assert!(parse_untracked("src/a.rs\0", "src/a.rs"));
        assert!(!parse_untracked("src/a.rs", "src/a.rs"));
        assert!(!parse_untracked("", "src/a.rs"));
        assert!(!parse_untracked("src/a.rs\0src/a.rs\0", "src/a.rs"));
        assert!(!parse_untracked("dir/src/a.rs\0", "src/a.rs"));
        assert!(!parse_untracked("bad\u{fffd}.rs\0", "bad\u{fffd}.rs"));
    }

    #[test]
    fn blob_size_is_decimal_lf_and_capped() {
        assert_eq!(parse_blob_size("0\n"), Some(0));
        assert_eq!(parse_blob_size("4194304\n"), Some(4_194_304));
        assert_eq!(parse_blob_size("4194305\n"), None);
        assert_eq!(parse_blob_size("12"), None);
        assert_eq!(parse_blob_size("+1\n"), None);
        assert_eq!(parse_blob_size("\n"), None);
        assert_eq!(
            parse_blob_size("999999999999999999999999999999999999\n"),
            None
        );
    }
}
