use std::fs;
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::App;
use crate::plugin_manager::test_client::{client, client_at};

use super::common::{app, configure_plugin_manager, temp_dir};

fn confirm(app: &mut App) {
    app.handle_plugin_prompt_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

pub(super) fn install(app: &mut App, root: &Path) {
    configure_plugin_manager(app, root);
    app.plugin_manager.set_client(Box::new(client("")));
    super::common::load_plugins(app, root);
    app.handle_plugin_command("install owner/repo");
    confirm(app);
}

fn status_text(app: &App) -> String {
    match (&app.message, &app.pager) {
        (Some(message), _) => message.clone(),
        (None, Some(lines)) => lines.join("\n"),
        (None, None) => String::new(),
    }
}

#[test]
fn install_requires_a_source() {
    let mut app = app();
    app.handle_plugin_command("install");
    assert_eq!(
        app.message.as_deref(),
        Some("Usage: plugin install <owner/repo[@ref]>")
    );
}

#[test]
fn install_shows_one_confirmation_and_enables_the_plugin() {
    let root = temp_dir("manager-install");
    let mut app = app();
    configure_plugin_manager(&mut app, &root);
    app.plugin_manager.set_client(Box::new(client("")));
    super::common::load_plugins(&mut app, &root);
    app.handle_plugin_command("install owner/repo");
    assert!(app.is_plugin_prompt_active());
    let message = app.message.clone().expect("prompt message");
    assert!(message.contains("owner/repo"));
    let (lines, _) = app.plugin_prompt_items().expect("prompt lines");
    for expected in [
        "author: owner",
        "signer: Owner <owner@example.com>",
        "api: 1",
        "repository: owner/repo",
        "ui.message unscoped",
    ] {
        assert!(
            lines.iter().any(|line| line.contains(expected)),
            "missing {expected}"
        );
    }
    confirm(&mut app);
    assert!(!app.is_plugin_prompt_active());
    assert!(app.plugins.contains("echo"));
    assert!(app.plugin_manager.lock().plugins["echo"].enabled);
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn update_without_api_changes_applies_without_confirmation() {
    let root = temp_dir("manager-update-silent");
    let mut app = app();
    install(&mut app, &root);
    let commit = "1123456789abcdef0123456789abcdef01234567";
    app.plugin_manager
        .set_client(Box::new(client_at("", commit)));
    app.handle_plugin_command("update echo");
    assert!(!app.is_plugin_prompt_active());
    assert_eq!(
        app.plugin_manager.lock().plugins["echo"].commit.as_str(),
        commit
    );
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn update_with_new_host_apis_prompts_once() {
    let root = temp_dir("manager-update-prompt");
    let mut app = app();
    install(&mut app, &root);
    app.plugin_manager.set_client(Box::new(client_at(
        "\"editor.read\" = true\n",
        "1123456789abcdef0123456789abcdef01234567",
    )));
    app.handle_plugin_command("update echo");
    assert!(app.is_plugin_prompt_active());
    let (lines, _) = app.plugin_prompt_items().expect("prompt lines");
    assert!(lines.iter().any(|line| line == "editor.read"));
    assert!(lines
        .iter()
        .any(|line| line == "signer: Owner <owner@example.com>"));
    confirm(&mut app);
    assert!(!app.is_plugin_prompt_active());
    assert!(app.plugin_manager.lock().plugins["echo"].enabled);
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn disable_and_enable_managed_plugin() {
    let root = temp_dir("manager-disable");
    let mut app = app();
    install(&mut app, &root);
    app.handle_plugin_command("disable echo");
    assert!(!app.plugin_manager.lock().plugins["echo"].enabled);
    assert!(!app.plugins.contains("echo"));
    app.handle_plugin_command("enable echo");
    assert!(app.plugin_manager.lock().plugins["echo"].enabled);
    assert!(app.plugins.contains("echo"));
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn list_marks_disabled_managed_plugins_experimental() {
    let root = temp_dir("manager-list-api");
    let mut app = app();
    install(&mut app, &root);
    app.handle_plugin_command("disable echo");
    app.handle_plugin_command("list");
    let lines = app.pager.as_ref().expect("pager");
    assert!(lines.iter().any(|line| line.starts_with("echo")
        && line.contains(" experimental ")
        && line.contains(" disabled ")));
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn development_plugins_are_not_managed() {
    let root = temp_dir("manager-dev");
    let mut app = app();
    configure_plugin_manager(&mut app, &root);
    super::common::manifest(&root);
    super::common::load_plugins(&mut app, &root);
    app.handle_plugin_command("disable echo");
    assert!(status_text(&app).contains("development plugin"));
    app.handle_plugin_command("remove echo");
    assert!(status_text(&app).contains("development plugin"));
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preserves_plugin_data_across_lifecycle_changes() {
    let root = temp_dir("manager-data");
    let mut app = app();
    install(&mut app, &root);
    let data = root.join("plugin-data/echo");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state"), "private").unwrap();

    app.handle_plugin_command("disable echo");
    app.handle_plugin_command("enable echo");
    app.plugin_manager.set_client(Box::new(client_at(
        "",
        "1123456789abcdef0123456789abcdef01234567",
    )));
    app.handle_plugin_command("update echo");
    #[cfg(feature = "wasm")]
    app.plugins.restart(Some("echo")).unwrap();

    assert_eq!(fs::read_to_string(data.join("state")).unwrap(), "private");
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_and_development_plugins_use_separate_data_roots() {
    let root = temp_dir("manager-data-roots");
    let mut app = app();
    install(&mut app, &root);
    let managed = app
        .plugins
        .plugins()
        .iter()
        .find(|plugin| plugin.manifest.name == "echo")
        .and_then(|plugin| plugin.data_dir.clone())
        .unwrap();
    app.plugins.shutdown();

    let mut dev = super::common::app();
    configure_plugin_manager(&mut dev, &root);
    fs::remove_dir_all(root.join("installed")).unwrap();
    super::common::write_manifest(&root, "dev-only", "0.1.0", "");
    super::common::load_plugins(&mut dev, &root);
    let development = dev
        .plugins
        .plugins()
        .iter()
        .find(|plugin| plugin.manifest.name == "dev-only")
        .and_then(|plugin| plugin.data_dir.clone())
        .unwrap();

    assert_eq!(managed, root.join("plugin-data/echo"));
    assert_eq!(development, root.join("plugin-data-dev/dev-only"));
    dev.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn remove_prompt_lists_paths_and_deletes_plugin_data() {
    let root = temp_dir("manager-remove-prompt");
    let mut app = app();
    install(&mut app, &root);
    let data = root.join("plugin-data/echo");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state"), "private").unwrap();

    app.handle_plugin_command("remove echo");
    let (lines, _) = app.plugin_prompt_items().expect("prompt lines");
    for expected in [
        format!("code: {}", root.join("installed/echo").display()),
        format!(
            "lockfile entry: {} (echo)",
            root.join("plugins.lock").display()
        ),
        format!(
            "settings entry: {} (echo)",
            root.join("plugins.toml").display()
        ),
        format!("private data: {}", data.display()),
    ] {
        assert!(
            lines.iter().any(|line| line == &expected),
            "missing {expected}"
        );
    }
    confirm(&mut app);

    assert!(!root.join("installed/echo").exists());
    assert!(!data.exists());
    assert!(!app.plugin_manager.lock().plugins.contains_key("echo"));
    app.plugins.shutdown();
    fs::remove_dir_all(root).unwrap();
}
