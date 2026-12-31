use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use super::scaffold::{self, Options};

const PLUGIN_NAME: &str = "scaffold-demo";

#[test]
#[ignore = "builds a nested cargo project"]
fn scaffold_builds_and_runs() {
    let sdk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kawi-plugin-sdk");
    scaffold_and_test(Options {
        name: PLUGIN_NAME.to_string(),
        sdk_path: Some(sdk),
    });
}

#[test]
#[ignore = "builds a nested cargo project from crates.io"]
fn published_scaffold_builds_and_runs() {
    scaffold_and_test(Options {
        name: PLUGIN_NAME.to_string(),
        sdk_path: None,
    });
}

fn scaffold_and_test(options: Options) {
    let directory = temp_root();
    scaffold::create_project(&directory, &options).unwrap();
    super::test::run(&[directory.to_string_lossy().into_owned()]).unwrap();
    fs::remove_dir_all(directory).unwrap();
}

fn temp_root() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("kawi-plugin-cli-{}-{nanos}", std::process::id()))
}
