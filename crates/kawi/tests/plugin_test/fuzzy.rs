use serde_json::json;

use crate::support::{assert_success, Project};

const COMMAND: &str = "fuzzy-finder.find-files";

#[test]
fn find_files_accepts_a_result_while_polling_and_waiting_for_input() {
    let project = Project::new("fuzzy-finder");
    project.install_example("plugins/fuzzy-finder/fuzzy-finder.wasm");
    project.write_case(
        "accept.json",
        &json!({
            "replies": {
                "command.register": [{
                    "ok": {
                        "id": "find-files",
                        "name": COMMAND,
                        "title": "Find Files",
                        "description": "Find workspace files by name",
                        "aliases": []
                    }
                }],
                "keymap.set": [{
                    "ok": {
                        "mode": "normal",
                        "keys": "<leader>pf",
                        "command": COMMAND,
                        "description": "Find Files"
                    }
                }],
                "process.open": [{ "ok": { "job": 1 } }],
                "ui.overlay_open": [{
                    "ok": { "overlay": 7, "width": 60, "height": 12 }
                }],
                "ui.overlay_wait": [{
                    "hold": "accept",
                    "ok": {
                        "kind": "key",
                        "value": { "key": { "kind": "enter" }, "modifiers": [] }
                    }
                }],
                "ui.overlay_update": [{ "ok": null }, { "ok": null }],
                "buffer.open": [{
                    "ok": {
                        "buffer": 2,
                        "revision": 1,
                        "path": "$WORKSPACE/beta.txt",
                        "language": null,
                        "modified": false,
                        "text": null
                    }
                }],
                "window.list": [{
                    "ok": [{
                        "window": 9,
                        "buffer": 2,
                        "active": false,
                        "width": 80,
                        "height": 24
                    }]
                }],
                "window.focus": [{
                    "ok": {
                        "window": 9,
                        "buffer": 2,
                        "active": true,
                        "width": 80,
                        "height": 24
                    }
                }],
                "ui.overlay_close": [{ "ok": null }]
            },
            "steps": [
                {
                    "start": "find-files",
                    "handle": "find",
                    "requests": {
                        "unordered": [
                            "command.register",
                            "keymap.set",
                            "process.open",
                            "ui.overlay_open",
                            "ui.overlay_wait"
                        ]
                    }
                },
                {
                    "job": 1,
                    "output": {
                        "stream": "stdout",
                        "data": "alpha.txt\0beta.txt\0",
                        "truncated": false
                    }
                },
                {
                    "job": 1,
                    "exit": { "state": "exited", "exit_code": 0, "signal": null }
                },
                {
                    "release": "accept",
                    "requests": [
                        { "method": "buffer.open", "params": { "path": "$WORKSPACE/beta.txt" } },
                        "window.list",
                        { "method": "window.focus", "params": { "window": 9 } },
                        { "method": "ui.overlay_close", "params": { "overlay": 7 } }
                    ]
                },
                {
                    "finish": "find",
                    "expect": { "ok": null },
                    "requests": []
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/accept.json"), "{output}");
}
