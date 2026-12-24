use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

const WIT_SHA256: &str = "9e1f752a8cbe2c0e90910e69610aec9153609775d53e08356e85dcf7ff228784";
const METADATA_SHA256: &str = "085372546b91b656b4130892aaa8e11e0ea6243711b24f932ea6f6088c4d9bbe";

fn contract_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kawi-plugin-sdk/wit")
}

fn sha256(path: &Path) -> String {
    let bytes = fs::read(path).expect("read contract source");
    let digest = Sha256::digest(bytes);
    format!("{digest:x}")
}

#[test]
fn contract_sources_match_the_snapshot() {
    let dir = contract_dir();
    assert_eq!(
        sha256(&dir.join("plugin.wit")),
        WIT_SHA256,
        "WIT contract changed; review and update the snapshot"
    );
    assert_eq!(
        sha256(&dir.join("plugin.metadata.toml")),
        METADATA_SHA256,
        "contract metadata changed; review and update the snapshot"
    );
}

#[test]
fn generated_contract_files_match_the_generator() {
    let output = Command::new(env!("CARGO_BIN_EXE_plugin-contract"))
        .arg("--check")
        .output()
        .expect("run plugin-contract");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
