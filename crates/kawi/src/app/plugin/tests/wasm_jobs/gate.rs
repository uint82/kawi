use std::fs;

use kawi_plugin::{Capability, ProcessOpenResult};
use serde_json::{json, Value};

use crate::app::plugin::tests::common::{app, load_plugins, temp_dir};

use super::{write_plugin, PLUGIN};

#[test]
fn denied_process_close_stdin_through_the_host_gate_keeps_stdin_open() {
    let root = temp_dir("wasm-process-close-stdin-gate");
    write_plugin(&root);
    let mut app = app();
    assert!(load_plugins(&mut app, &root).is_empty());

    let value = app
        .handle_plugin_request(
            PLUGIN,
            "process.open",
            json!({ "command": "/bin/cat", "stdin": "pipe" }),
        )
        .expect("open");
    let open: ProcessOpenResult = serde_json::from_value(value).expect("open result");
    let mut grants = app.plugins.capabilities.snapshot();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&Capability::ProcessSpawn);
    app.plugins.capabilities.replace(grants);

    let redraw = app.handle_plugin_host_request(
        PLUGIN,
        Value::Null,
        "process.close_stdin",
        json!({ "job": open.job }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs(PLUGIN)
        .iter()
        .any(|line| line == "denied process.spawn"));
    app.handle_plugin_request(
        PLUGIN,
        "process.write",
        json!({ "job": open.job, "data": "still open\n" }),
    )
    .expect("denied close must leave stdin open");
    app.handle_plugin_request(PLUGIN, "process.kill", json!({ "job": open.job }))
        .expect("kill");
    fs::remove_dir_all(root).unwrap();
}
