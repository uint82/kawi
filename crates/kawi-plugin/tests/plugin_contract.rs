use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

const WIT_SHA256: &str = "deee8b0814846363e6345d2c3db2b870f03afbd92f52cb68ca1c5ed444a1cd23";
const METADATA_SHA256: &str = "9acb77db3e567927ccd959a01aaad828b6b1ead42a872e05859b7522d6110efc";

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
