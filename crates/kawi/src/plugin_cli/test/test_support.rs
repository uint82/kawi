use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use super::model::Case;
use super::script;

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

pub fn parse_case(value: Value) -> Result<Case, String> {
    script::parse_case(&value, "default")
}

pub fn parse_case_named(value: Value, name: &str) -> Result<Case, String> {
    script::parse_case(&value, name)
}

pub fn temp_root(label: &str) -> PathBuf {
    let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "kawi-plugin-test-unit-{label}-{}-{id}",
        std::process::id()
    ))
}
