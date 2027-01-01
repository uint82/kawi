use kawi_plugin_sdk::process_jobs::StdinMode;

use crate::config::{build_invocation, Settings};

#[test]
fn builds_the_fixed_rustfmt_invocation() {
    let settings = Settings {
        format_after_save: true,
        edition: "2021".to_string(),
        timeout_ms: 1000,
    };
    let params = build_invocation(&settings);
    assert_eq!(params.command, "rustfmt");
    assert_eq!(
        params.args,
        ["--emit", "stdout", "--edition", "2021", "--quiet"]
    );
    assert_eq!(params.cwd.as_deref(), Some("$WORKSPACE"));
    assert!(params.env.is_empty());
    assert_eq!(params.stdin, StdinMode::Pipe);
}
