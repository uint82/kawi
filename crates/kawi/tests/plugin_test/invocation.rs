use serde_json::json;

use crate::support::{
    assert_failure, assert_success, Project, COMMANDS_BODY, ORDERING_CAPABILITIES,
};

#[test]
fn an_invocation_matches_the_ordered_host_requests_and_its_result() {
    let project = Project::new("ordered-invocation");
    project.install("ordering.wasm", ORDERING_CAPABILITIES);
    project.write_case(
        "wrap.json",
        &json!({
            "name": "wraps the word under the cursor",
            "replies": {
                "editor.get_state": [{
                    "ok": {
                        "buffer": 1,
                        "revision": 7,
                        "path": null,
                        "language": "rust",
                        "mode": "normal",
                        "cursor": { "line": 0, "byte_column": 0 },
                        "selection": null,
                        "text": null
                    }
                }],
                "editor.get_lines": [{
                    "ok": {
                        "buffer": 1,
                        "revision": 7,
                        "start_line": 0,
                        "lines": ["hello world"]
                    }
                }],
                "editor.apply_edit": [{ "ok": { "revision": 8 } }]
            },
            "steps": [
                {
                    "start": "wrap",
                    "handle": "wrap",
                    "requests": [
                        {
                            "method": "editor.get_state",
                            "params": { "include_text": false }
                        },
                        {
                            "method": "editor.get_lines",
                            "params": { "start_line": 0, "line_count": 1 }
                        },
                        {
                            "method": "editor.apply_edit",
                            "params": {
                                "buffer": 1,
                                "revision": 7,
                                "edits": [{
                                    "start": { "line": 0, "byte_column": 0 },
                                    "end": { "line": 0, "byte_column": 5 },
                                    "text": "(hello)"
                                }]
                            }
                        }
                    ]
                },
                {
                    "finish": "wrap",
                    "expect": { "ok": null }
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(
        output.contains("ok tests/wrap.json - wraps the word under the cursor"),
        "{output}"
    );
}

#[test]
fn a_command_placeholder_resolves_in_args_results_and_host_messages() {
    let project = Project::new("command-placeholder");
    project.install("commands.wasm", COMMANDS_BODY);
    project.write_case(
        "greet.json",
        &json!({
            "replies": {
                "command.register": [{
                    "ok": {
                        "id": "greet",
                        "name": "probe.greet",
                        "title": "Greet",
                        "description": "",
                        "aliases": []
                    }
                }],
                "command.list": [{
                    "ok": [{
                        "id": "greet",
                        "name": "probe.greet",
                        "title": "Greet",
                        "description": "",
                        "aliases": []
                    }]
                }],
                "keymap.set": [{ "ok": null }],
                "keymap.list": [{
                    "ok": [{
                        "mode": "normal",
                        "keys": "<leader>pg",
                        "command": "probe.greet",
                        "description": null
                    }]
                }],
                "ui.message": [{ "ok": null }]
            },
            "steps": [
                {
                    "start": "greet",
                    "handle": "greet",
                    "args": ["$WORKSPACE"],
                    "requests": [
                        "command.register",
                        "command.list",
                        "keymap.set",
                        "keymap.list",
                        {
                            "method": "ui.message",
                            "params": { "message": "greet:$WORKSPACE" }
                        }
                    ]
                },
                {
                    "finish": "greet",
                    "expect": { "ok": "$WORKSPACE" }
                }
            ]
        }),
    );

    let output = assert_success(project.run_test());
    assert!(output.contains("ok tests/greet.json"), "{output}");
}

#[test]
fn a_command_registration_response_that_fails_init_is_reported() {
    let project = Project::new("command-init-failure");
    project.install("commands.wasm", COMMANDS_BODY);
    project.write_case(
        "bad-init.json",
        &json!({
            "replies": {
                "command.register": [{
                    "ok": {
                        "id": "greet",
                        "name": "probe.other",
                        "title": "Greet",
                        "description": "",
                        "aliases": []
                    }
                }]
            },
            "steps": [{ "start": "greet", "handle": "greet" }]
        }),
    );

    let output = assert_failure(project.run_test());
    assert!(
        output.contains("FAIL tests/bad-init.json - bad-init"),
        "{output}"
    );
    assert!(output.contains("activation failed"), "{output}");
    assert!(output.contains("unexpected command name"), "{output}");
}
