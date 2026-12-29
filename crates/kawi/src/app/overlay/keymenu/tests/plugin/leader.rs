use crossterm::event::KeyCode;

use super::super::{app, items, key};
use super::support::{bind_plugin, breadcrumb, plugin_command, BindingSpec};

#[test]
fn leader_menu_lists_fuzzy_find_files_at_prefix() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Find workspace files by name");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Find Files")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(
        items(&app),
        [
            "c  code tools",
            "d  diagnostics",
            "e  explorer",
            "f  find",
            "p  Find Files",
            "r  rename",
            "s  symbols",
            "t  tasks and terminal",
            "v  git actions",
        ]
    );
    app.handle_key(key(KeyCode::Char('p'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "p");
    assert_eq!(items(&app), ["f  Find Files"]);
}

#[test]
fn leader_menu_lists_surround_add_prefix() {
    let mut app = app();
    let command = plugin_command(
        &mut app,
        "test.add-parens",
        "Surround the target with parentheses",
    );
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>u(", Some("Surround Add Parentheses")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(
        items(&app),
        [
            "c  code tools",
            "d  diagnostics",
            "e  explorer",
            "f  find",
            "r  rename",
            "s  symbols",
            "t  tasks and terminal",
            "u  Surround Add Parentheses",
            "v  git actions",
        ]
    );
    app.handle_key(key(KeyCode::Char('u'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "u");
    assert_eq!(items(&app), ["(  Surround Add Parentheses"]);
}

#[test]
fn leader_menu_keeps_surround_change_separate_from_add() {
    let mut app = app();
    let command = plugin_command(
        &mut app,
        "test.change-parens",
        "Change surrounding delimiters to parentheses",
    );
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>U(", Some("Surround Change Parentheses")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(
        items(&app),
        [
            "c  code tools",
            "d  diagnostics",
            "e  explorer",
            "f  find",
            "r  rename",
            "s  symbols",
            "t  tasks and terminal",
            "U  Surround Change Parentheses",
            "v  git actions",
        ]
    );
    app.handle_key(key(KeyCode::Char('U'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "U");
    assert_eq!(items(&app), ["(  Surround Change Parentheses"]);
}

#[test]
fn visual_leader_menu_lists_only_visual_plugin_rows() {
    let mut app = app();
    let find = plugin_command(&mut app, "test.find", "Find workspace files by name");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Find Files")),
        find,
    );
    let surround = plugin_command(
        &mut app,
        "test.add-parens",
        "Surround the target with parentheses",
    );
    bind_plugin(
        &mut app,
        BindingSpec::visual("<leader>u(", Some("Surround Add Parentheses")),
        surround,
    );
    app.handle_key(key(KeyCode::Char('v'))).expect("visual");
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert_eq!(
        items(&app),
        ["c  code tools", "f  find", "u  Surround Add Parentheses"]
    );
    app.handle_key(key(KeyCode::Char('u'))).expect("prefix");
    assert_eq!(items(&app), ["(  Surround Add Parentheses"]);
}

#[test]
fn leader_menu_prefers_exact_plugin_binding() {
    let mut app = app();
    let exact = plugin_command(&mut app, "test.exact", "Exact P");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>p", Some("Exact P")),
        exact,
    );
    let longer = plugin_command(&mut app, "test.longer", "Longer PF");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Longer PF")),
        longer,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    let rows = items(&app);
    assert!(rows.contains(&"p  Exact P".to_string()));
    assert!(!rows.contains(&"p  Longer PF".to_string()));
    app.handle_key(key(KeyCode::Char('p'))).expect("prefix");
    assert_eq!(breadcrumb(&app), "p");
    assert_eq!(items(&app), ["f  Longer PF"]);
}

#[test]
fn leader_menu_prefers_shortest_plugin_binding() {
    let mut app = app();
    let long = plugin_command(&mut app, "test.long", "Long Plugin PFA");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pfa", Some("Long Plugin PFA")),
        long,
    );
    let short = plugin_command(&mut app, "test.short", "Short Plugin PF");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("Short Plugin PF")),
        short,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    let rows = items(&app);
    assert!(rows.contains(&"p  Short Plugin PF".to_string()));
    assert!(!rows.contains(&"p  Long Plugin PFA".to_string()));
}

#[test]
fn leader_menu_uses_first_plugin_binding_for_group_label() {
    let mut app = app();
    let add = plugin_command(&mut app, "test.add", "Surround Add Parentheses");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>u(", Some("Surround Add Parentheses")),
        add,
    );
    let delete = plugin_command(&mut app, "test.delete", "Surround Delete");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>ud", Some("Surround Delete")),
        delete,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    let rows = items(&app);
    assert!(rows.contains(&"u  Surround Add Parentheses".to_string()));
    assert!(!rows.contains(&"u  Surround Delete".to_string()));
}

#[test]
fn leader_menu_uses_command_description_when_binding_has_none() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Find workspace files by name");
    bind_plugin(&mut app, BindingSpec::normal("<leader>pf", None), command);
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    let rows = items(&app);
    assert!(rows.contains(&"p  Find workspace files by name".to_string()));
    app.handle_key(key(KeyCode::Char('p'))).expect("prefix");
    assert_eq!(items(&app), ["f  Find workspace files by name"]);
}

#[test]
fn leader_menu_trims_binding_description() {
    let mut app = app();
    let command = plugin_command(&mut app, "test.find", "Command description");
    bind_plugin(
        &mut app,
        BindingSpec::normal("<leader>pf", Some("  Find Files  ")),
        command,
    );
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert!(items(&app).contains(&"p  Find Files".to_string()));
}

#[test]
fn leader_menu_falls_back_to_command_name() {
    let mut app = app();
    let command = plugin_command(&mut app, "plugin.empty", "   ");
    bind_plugin(&mut app, BindingSpec::normal("<leader>pz", None), command);
    app.handle_key(key(KeyCode::Char(' '))).expect("leader");
    assert!(items(&app).contains(&"p  plugin.empty".to_string()));
}
