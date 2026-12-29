use std::fs;

use super::super::common::app;
use super::support::*;
use crate::keymap::{Binding, BindingOwner, BindingSource, KeyContext, KeySequence};

#[test]
fn exact_user_mapping_leaves_the_fixed_command_usable() {
    let root = temp_root("surround-conflict-command");
    install_plugin(&root);
    let mut app = app();
    let user_command = app.commands.find("none").expect("builtin command");
    let user_keys = KeySequence::parse("<leader>u(", &app.leaders).unwrap();
    app.keymaps.bind(
        &app.commands,
        BindingOwner::User,
        Binding::new(
            user_command,
            KeyContext::Normal,
            user_keys,
            BindingSource::User,
        ),
    );
    load(&mut app, &root);
    finish_startup(&mut app);

    assert_eq!(app.last_message(), None);
    assert_eq!(app.plugins.registered_keymaps("surround").len(), 30);
    app.editor.set_cursor_position(0, 2);
    command(&mut app, &FAMILIES[0].add_command());

    assert_eq!(app.editor.text_lines(), vec!["(alpha)"]);
    assert_eq!(app.cursor_position(), (0, 3));
    assert_eq!(
        binding(&app, "<leader>u(", KeyContext::Normal)
            .expect("user binding")
            .command,
        user_command
    );
    assert_eq!(
        binding(&app, "<leader>u(", KeyContext::Visual)
            .expect("visual binding")
            .source,
        BindingSource::Plugin
    );
    fs::remove_dir_all(root).unwrap();
}
