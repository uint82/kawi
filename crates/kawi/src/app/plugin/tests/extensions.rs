use std::fs;

use kawi_plugin::{
    PluginHostEvent, PluginStatus, RegisteredCommand, RegisteredKeymap, INVALID_PARAMS,
    MAX_RUNTIME_COMMANDS_PER_PLUGIN,
};
use serde_json::json;

use super::common::*;
use crate::command::CommandHandler;
use crate::keymap::BindingOwner;

fn loaded() -> (std::path::PathBuf, crate::app::App) {
    loaded_with_plugins(&[])
}

fn loaded_with_plugins(extra: &[&str]) -> (std::path::PathBuf, crate::app::App) {
    let root = temp_dir("extensions");
    manifest(&root);
    for name in extra {
        write_manifest(&root, name, "0.1.0", "");
    }
    let mut app = app();
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    (root, app)
}

#[derive(Debug, PartialEq, Eq)]
struct RuntimeCommandState {
    registered: Vec<RegisteredCommand>,
    command: Option<crate::command::CommandId>,
    alias: Option<crate::command::CommandId>,
    keymap: Option<crate::command::CommandId>,
}

fn runtime_command_state(
    app: &crate::app::App,
    keys: &crate::keymap::KeySequence,
) -> RuntimeCommandState {
    let mode = crate::keymap::KeyContext::Normal;
    RuntimeCommandState {
        registered: app.plugins.registered_commands("echo"),
        command: app.commands.find("echo.greet"),
        alias: app.commands.find("hello"),
        keymap: app
            .keymaps
            .binding_at(mode, keys.chords())
            .map(|binding| binding.command),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct KeymapState {
    registered: Vec<RegisteredKeymap>,
    binding: Option<(crate::keymap::BindingSource, crate::command::CommandId)>,
}

fn keymap_state(app: &crate::app::App, keys: &crate::keymap::KeySequence) -> KeymapState {
    let mode = crate::keymap::KeyContext::Normal;
    KeymapState {
        registered: app.plugins.registered_keymaps("echo"),
        binding: app
            .keymaps
            .binding_at(mode, keys.chords())
            .map(|binding| (binding.source, binding.command)),
    }
}

fn register(app: &mut crate::app::App) -> RegisteredCommand {
    let value = app
        .handle_plugin_request(
            "echo",
            "command.register",
            json!({
                "id": "greet",
                "title": "Greet",
                "description": "Say hello",
                "aliases": ["hello"]
            }),
        )
        .expect("register");
    serde_json::from_value(value).expect("registered command")
}

#[test]
fn registers_runtime_commands_with_aliases_and_args() {
    let (root, mut app) = loaded();
    let registered = register(&mut app);
    assert_eq!(registered.name, "echo.greet");
    assert_eq!(registered.description, "Say hello");
    let id = app.commands.find("echo.greet").expect("command");
    assert_eq!(app.commands.find("hello"), Some(id));
    let Some(CommandHandler::Plugin(target)) = app.commands.spec(id).map(|spec| spec.handler)
    else {
        panic!("plugin target");
    };
    assert!(app.plugins.target_accepts_args(target));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_command_register_through_the_host_gate_adds_no_command() {
    let (root, mut app) = loaded();

    let redraw = app.handle_plugin_host_request(
        "echo",
        serde_json::Value::Null,
        "command.register",
        json!({
            "id": "blocked",
            "title": "Blocked",
            "aliases": ["blocked"]
        }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs("echo")
        .iter()
        .any(|line| line == "denied editor.commands"));
    assert!(app.commands.find("echo.blocked").is_none());
    assert!(app.commands.find("blocked").is_none());
    assert!(app.plugins.registered_commands("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

fn assert_denied_listing_logs_only_denial(
    app: &mut crate::app::App,
    method: &str,
    capability: &str,
) {
    let mut expected_logs = app.plugins.logs("echo");
    let redraw = app.handle_plugin_host_request("echo", serde_json::Value::Null, method, json!({}));

    assert!(!redraw);
    expected_logs.extend([
        format!("denied {capability}"),
        format!("{capability} is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call"),
    ]);
    assert_eq!(app.plugins.logs("echo"), expected_logs);
}

#[test]
fn denied_command_list_through_the_host_gate_logs_only_the_denial() {
    let (root, mut app) = loaded();
    register(&mut app);
    let commands = app.plugins.registered_commands("echo");

    assert_denied_listing_logs_only_denial(&mut app, "command.list", "editor.commands");

    assert_eq!(app.plugins.registered_commands("echo"), commands);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lists_and_unregisters_runtime_commands() {
    let (root, mut app) = loaded();
    register(&mut app);
    set_keymap(&mut app, "normal", "<leader>pg", "hello");
    let mode = crate::keymap::KeyContext::Normal;
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    assert!(app.keymaps.binding_at(mode, keys.chords()).is_some());
    let value = app
        .handle_plugin_request("echo", "command.list", json!({}))
        .expect("list");
    let commands: Vec<RegisteredCommand> = serde_json::from_value(value).expect("commands");
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].id, "greet");
    app.handle_plugin_request("echo", "command.unregister", json!({ "id": "greet" }))
        .expect("unregister");
    assert!(app.commands.find("echo.greet").is_none());
    assert!(app.commands.find("hello").is_none());
    assert!(app.keymaps.binding_at(mode, keys.chords()).is_none());
    let error = app
        .handle_plugin_request("echo", "command.unregister", json!({ "id": "greet" }))
        .expect_err("unregistered");
    assert_eq!(error.code, INVALID_PARAMS);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reuses_target_slots_after_unregistering_a_command() {
    let (root, mut app) = loaded();
    register(&mut app);
    let before = app.plugins.targets.len();
    app.handle_plugin_request("echo", "command.unregister", json!({ "id": "greet" }))
        .expect("unregister");
    let registered = register(&mut app);
    assert_eq!(app.plugins.targets.len(), before);
    let id = app.commands.find(&registered.name).expect("command");
    let Some(CommandHandler::Plugin(target)) = app.commands.spec(id).map(|spec| spec.handler)
    else {
        panic!("plugin target");
    };
    assert_eq!(app.plugins.target(target), Some(("echo", "greet")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_duplicate_and_reserved_runtime_commands() {
    let (root, mut app) = loaded();
    register(&mut app);
    let active_targets = app.plugins.targets.iter().flatten().count();
    let greet = app.commands.find("echo.greet").expect("runtime command");
    let error = app
        .handle_plugin_request(
            "echo",
            "command.register",
            json!({
                "id": "greet",
                "title": "Again",
                "aliases": []
            }),
        )
        .expect_err("duplicate");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(app.commands.find("echo.greet"), Some(greet));
    assert_eq!(app.plugins.registered_commands("echo").len(), 1);
    let ping = app.commands.find("echo.ping").expect("manifest command");
    let error = app
        .handle_plugin_request(
            "echo",
            "command.register",
            json!({
                "id": "ping",
                "title": "Shadow",
                "aliases": []
            }),
        )
        .expect_err("manifest command");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(app.commands.find("echo.ping"), Some(ping));
    assert_eq!(app.plugins.registered_commands("echo").len(), 1);
    assert_eq!(app.plugins.targets.iter().flatten().count(), active_targets);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejected_command_registration_at_the_limit_leaves_registered_commands_unchanged() {
    let (root, mut app) = loaded();
    for index in 0..MAX_RUNTIME_COMMANDS_PER_PLUGIN {
        app.handle_plugin_request(
            "echo",
            "command.register",
            json!({
                "id": format!("cmd{index}"),
                "title": "Command",
                "aliases": []
            }),
        )
        .expect("within limit");
    }
    let targets = app.plugins.targets.len();

    let error = app
        .handle_plugin_request(
            "echo",
            "command.register",
            json!({
                "id": "overflow",
                "title": "Overflow",
                "aliases": []
            }),
        )
        .expect_err("over limit");

    assert_eq!(error.code, INVALID_PARAMS);
    assert!(app.commands.find("echo.overflow").is_none());
    assert_eq!(
        app.plugins.registered_commands("echo").len(),
        MAX_RUNTIME_COMMANDS_PER_PLUGIN
    );
    assert_eq!(app.plugins.targets.len(), targets);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_command_unregister_through_the_host_gate_keeps_command_and_keymap() {
    let (root, mut app) = loaded();
    register(&mut app);
    set_keymap(&mut app, "normal", "<leader>pg", "hello");
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let before = runtime_command_state(&app, &keys);

    let redraw = app.handle_plugin_host_request(
        "echo",
        serde_json::Value::Null,
        "command.unregister",
        json!({ "id": "greet" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs("echo")
        .iter()
        .any(|line| line == "denied editor.commands"));
    assert_eq!(runtime_command_state(&app, &keys), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_unregister_a_runtime_command() {
    let (root, mut app) = loaded_with_plugins(&["other"]);
    register(&mut app);
    set_keymap(&mut app, "normal", "<leader>pg", "hello");
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let before = runtime_command_state(&app, &keys);

    let error = app
        .handle_plugin_request("other", "command.unregister", json!({ "id": "greet" }))
        .expect_err("wrong plugin");

    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(runtime_command_state(&app, &keys), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_a_plugin_removes_runtime_commands() {
    let (root, mut app) = loaded();
    register(&mut app);
    app.handle_plugin_event(PluginHostEvent::StatusChanged {
        plugin: "echo".to_string(),
        status: PluginStatus::Stopped,
    });
    assert!(app.commands.find("echo.greet").is_none());
    assert!(app.commands.find("hello").is_none());
    assert!(app.plugins.registered_commands("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registers_lists_replaces_and_removes_runtime_keymaps() {
    let (root, mut app) = loaded();
    let registered = set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    assert_eq!(registered.keys, "<leader>pg");
    let mode = crate::keymap::KeyContext::Normal;
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let binding = app
        .keymaps
        .binding_at(mode, keys.chords())
        .expect("binding");
    assert_eq!(binding.source, crate::keymap::BindingSource::Plugin);
    let value = app
        .handle_plugin_request("echo", "keymap.list", json!({}))
        .expect("list");
    let keymaps: Vec<RegisteredKeymap> = serde_json::from_value(value).expect("keymaps");
    assert_eq!(keymaps.len(), 1);
    set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    let value = app
        .handle_plugin_request("echo", "keymap.list", json!({}))
        .expect("list");
    let keymaps: Vec<RegisteredKeymap> = serde_json::from_value(value).expect("keymaps");
    assert_eq!(keymaps.len(), 1);
    let aliases = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    app.handle_plugin_request(
        "echo",
        "keymap.remove",
        json!({ "mode": "normal", "keys": "<leader>pg" }),
    )
    .expect("remove");
    assert!(app.keymaps.binding_at(mode, aliases.chords()).is_none());
    assert!(app.plugins.registered_keymaps("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_keymap_set_through_the_host_gate_adds_no_binding() {
    let (root, mut app) = loaded();
    let mode = crate::keymap::KeyContext::Normal;
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();

    let redraw = app.handle_plugin_host_request(
        "echo",
        serde_json::Value::Null,
        "keymap.set",
        json!({
            "mode": "normal",
            "keys": "<leader>pg",
            "command": "echo.ping"
        }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs("echo")
        .iter()
        .any(|line| line == "denied editor.keymaps"));
    assert!(app.keymaps.binding_at(mode, keys.chords()).is_none());
    assert!(app.plugins.registered_keymaps("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_keymap_list_through_the_host_gate_logs_only_the_denial() {
    let (root, mut app) = loaded();
    set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let before = keymap_state(&app, &keys);

    assert_denied_listing_logs_only_denial(&mut app, "keymap.list", "editor.keymaps");

    assert_eq!(keymap_state(&app, &keys), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_keymap_remove_through_the_host_gate_keeps_binding() {
    let (root, mut app) = loaded();
    set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let before = keymap_state(&app, &keys);

    let redraw = app.handle_plugin_host_request(
        "echo",
        serde_json::Value::Null,
        "keymap.remove",
        json!({ "mode": "normal", "keys": "<leader>pg" }),
    );

    assert!(!redraw);
    assert!(app
        .plugins
        .logs("echo")
        .iter()
        .any(|line| line == "denied editor.keymaps"));
    assert_eq!(keymap_state(&app, &keys), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn another_plugin_cannot_remove_a_runtime_keymap() {
    let (root, mut app) = loaded_with_plugins(&["other"]);
    set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let before = keymap_state(&app, &keys);

    let error = app
        .handle_plugin_request(
            "other",
            "keymap.remove",
            json!({ "mode": "normal", "keys": "<leader>pg" }),
        )
        .expect_err("wrong plugin");

    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(keymap_state(&app, &keys), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn allows_runtime_keymap_collisions_and_reports_cross_plugin_shadowing() {
    let (root, mut app) = loaded();
    app.keymaps.remove_plugin(&app.commands, "echo");
    let mode = crate::keymap::KeyContext::Normal;
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    let target = app.plugins.targets.len() as u32;
    app.commands
        .register_plugin(crate::command::PluginCommandRegistration {
            name: "other.ping".to_string(),
            aliases: Vec::new(),
            description: "Ping".to_string(),
            plugin: "other".to_string(),
            target,
        })
        .unwrap();
    app.plugins
        .targets
        .push(Some(crate::app::plugin::runtime::PluginCommandTarget {
            plugin: "other".to_string(),
            command: "ping".to_string(),
            required: Vec::new(),
            coalesce: false,
            accepts_args: false,
        }));
    let other = app.commands.find("other.ping").expect("other");
    app.keymaps.bind(
        &app.commands,
        BindingOwner::Plugin("other".to_string()),
        crate::keymap::Binding::new(
            other,
            mode,
            keys.clone(),
            crate::keymap::BindingSource::Plugin,
        ),
    );
    let value = app
        .handle_plugin_request(
            "echo",
            "keymap.set",
            json!({
                "mode": "normal",
                "keys": "<leader>pg",
                "command": "echo.ping"
            }),
        )
        .expect("plugin binding accepted");
    let _: RegisteredKeymap = serde_json::from_value(value).expect("keymap");
    let warnings = app
        .plugins
        .warnings
        .get("echo")
        .cloned()
        .unwrap_or_default();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("shadows plugin other")),
        "{warnings:?}"
    );
    let echo = app.commands.find("echo.ping").expect("echo");
    let binding = app
        .keymaps
        .binding_at(mode, keys.chords())
        .expect("echo binding");
    assert_eq!(binding.source, crate::keymap::BindingSource::Plugin);
    assert_eq!(binding.command, echo);
    let user_command = app.commands.find("file.save").expect("builtin");
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        crate::keymap::Binding::new(
            user_command,
            mode,
            keys.clone(),
            crate::keymap::BindingSource::User,
        ),
    );
    assert_eq!(
        app.keymaps
            .binding_at(mode, keys.chords())
            .expect("user binding")
            .command,
        user_command
    );
    app.keymaps
        .unbind(&app.commands, &BindingOwner::User, mode, &keys);
    assert_eq!(
        app.keymaps
            .binding_at(mode, keys.chords())
            .expect("plugin binding revealed")
            .command,
        echo
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_runtime_keymaps_with_reserved_prefixes() {
    let (root, mut app) = loaded();
    let mode = crate::keymap::KeyContext::Normal;
    for keys in ["1", "\"a"] {
        let error = app
            .handle_plugin_request(
                "echo",
                "keymap.set",
                json!({
                    "mode": "normal",
                    "keys": keys,
                    "command": "echo.ping"
                }),
            )
            .expect_err("reserved prefix");
        assert_eq!(error.code, INVALID_PARAMS);
        let parsed = crate::keymap::KeySequence::parse(keys, &app.leaders).unwrap();
        assert!(app.keymaps.binding_at(mode, parsed.chords()).is_none());
    }
    assert!(app.plugins.registered_keymaps("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn allows_runtime_keymaps_that_shadow_a_user_prefix() {
    let (root, mut app) = loaded();
    let user_command = app.commands.find("file.save").expect("builtin");
    let mode = crate::keymap::KeyContext::Normal;
    let user_keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        crate::keymap::Binding::new(
            user_command,
            mode,
            user_keys.clone(),
            crate::keymap::BindingSource::User,
        ),
    );
    let value = app
        .handle_plugin_request(
            "echo",
            "keymap.set",
            json!({
                "mode": "normal",
                "keys": "<leader>p",
                "command": "echo.ping"
            }),
        )
        .expect("prefix allowed");
    let _: RegisteredKeymap = serde_json::from_value(value).expect("keymap");
    let attempted = crate::keymap::KeySequence::parse("<leader>p", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(mode, attempted.chords())
            .expect("plugin binding")
            .source,
        crate::keymap::BindingSource::Plugin
    );
    assert_eq!(
        app.keymaps
            .binding_at(mode, user_keys.chords())
            .expect("user binding")
            .command,
        user_command
    );
    assert_eq!(app.plugins.registered_keymaps("echo").len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn allows_runtime_keymaps_that_extend_a_user_prefix() {
    let (root, mut app) = loaded();
    let user_command = app.commands.find("file.save").expect("builtin");
    let mode = crate::keymap::KeyContext::Normal;
    let user_keys = crate::keymap::KeySequence::parse("<leader>p", &app.leaders).unwrap();
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        crate::keymap::Binding::new(
            user_command,
            mode,
            user_keys.clone(),
            crate::keymap::BindingSource::User,
        ),
    );
    let value = app
        .handle_plugin_request(
            "echo",
            "keymap.set",
            json!({
                "mode": "normal",
                "keys": "<leader>pg",
                "command": "echo.ping"
            }),
        )
        .expect("extension allowed");
    let _: RegisteredKeymap = serde_json::from_value(value).expect("keymap");
    let attempted = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(mode, attempted.chords())
            .expect("plugin binding")
            .source,
        crate::keymap::BindingSource::Plugin
    );
    assert_eq!(
        app.keymaps
            .binding_at(mode, user_keys.chords())
            .expect("user binding")
            .command,
        user_command
    );
    assert_eq!(app.plugins.registered_keymaps("echo").len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stopping_a_plugin_removes_runtime_keymaps() {
    let (root, mut app) = loaded();
    set_keymap(&mut app, "normal", "<leader>pg", "echo.ping");
    app.handle_plugin_event(PluginHostEvent::StatusChanged {
        plugin: "echo".to_string(),
        status: PluginStatus::Stopped,
    });
    let mode = crate::keymap::KeyContext::Normal;
    let keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    assert!(app.keymaps.binding_at(mode, keys.chords()).is_none());
    assert!(app.plugins.registered_keymaps("echo").is_empty());
    fs::remove_dir_all(root).unwrap();
}

fn set_keymap(
    app: &mut crate::app::App,
    mode: &str,
    keys: &str,
    command: &str,
) -> RegisteredKeymap {
    let value = app
        .handle_plugin_request(
            "echo",
            "keymap.set",
            json!({ "mode": mode, "keys": keys, "command": command }),
        )
        .expect("set keymap");
    serde_json::from_value(value).expect("keymap")
}

#[test]
fn keeps_manifest_keybindings_under_a_user_prefix() {
    let root = temp_dir("manifest_user_prefix");
    write_manifest(
        &root,
        "echo",
        "0.1.0",
        r#"
[[commands]]
id = "ping"
title = "Ping"

[commands.keybindings]
normal = ["<leader>p"]
"#,
    );
    let mut app = app();
    let user_command = app.commands.find("file.save").expect("builtin");
    let mode = crate::keymap::KeyContext::Normal;
    let user_keys = crate::keymap::KeySequence::parse("<leader>pg", &app.leaders).unwrap();
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        crate::keymap::Binding::new(
            user_command,
            mode,
            user_keys.clone(),
            crate::keymap::BindingSource::User,
        ),
    );
    let warnings = load_plugins(&mut app, &root);
    assert!(warnings.is_empty(), "{warnings:?}");
    let plugin_keys = crate::keymap::KeySequence::parse("<leader>p", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(mode, plugin_keys.chords())
            .expect("plugin binding")
            .source,
        crate::keymap::BindingSource::Plugin
    );
    assert_eq!(
        app.keymaps
            .binding_at(mode, user_keys.chords())
            .map(|binding| binding.source),
        Some(crate::keymap::BindingSource::User)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn user_prefix_and_plugin_extension_coexist_when_keymaps_reload() {
    let (root, mut app) = loaded();
    let user_command = app.commands.find("file.save").expect("builtin");
    let mode = crate::keymap::KeyContext::Normal;
    let user_keys = crate::keymap::KeySequence::parse("<leader>p", &app.leaders).unwrap();
    let mut load = crate::keymap::config::KeymapLoad::default();
    load.bindings.push(crate::keymap::Binding::new(
        user_command,
        mode,
        user_keys.clone(),
        crate::keymap::BindingSource::User,
    ));
    app.apply_keymaps(load);
    let plugin_keys = crate::keymap::KeySequence::parse("<leader>pp", &app.leaders).unwrap();
    assert_eq!(
        app.keymaps
            .binding_at(mode, plugin_keys.chords())
            .expect("plugin binding")
            .source,
        crate::keymap::BindingSource::Plugin
    );
    assert_eq!(
        app.keymaps
            .binding_at(mode, user_keys.chords())
            .map(|binding| binding.source),
        Some(crate::keymap::BindingSource::User)
    );
    fs::remove_dir_all(root).unwrap();
}
