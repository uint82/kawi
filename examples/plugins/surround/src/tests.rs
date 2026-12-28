use std::collections::BTreeSet;

use kawi_plugin_sdk::types::Argument;

use crate::delimiter::{
    resolve, CommandKind, DispatchError, Family, Operation, ResolvedCommand, Value, COMMANDS,
    DEFAULT_KEYMAPS,
};

#[test]
fn maps_every_open_and_close_token_to_its_family() {
    for family in Family::ALL {
        for token in [family.open(), family.close()] {
            let add = resolve("add", &[Value::Text(token)]).unwrap();
            assert_eq!(
                add,
                ResolvedCommand {
                    operation: Operation::Add,
                    family: Some(family),
                }
            );
            let change = resolve("change", &[Value::Text(token)]).unwrap();
            assert_eq!(change.operation, Operation::Change);
            assert_eq!(change.family, Some(family));
        }
    }
}

#[test]
fn trims_surrounding_whitespace_from_a_delimiter() {
    let resolved = resolve("add", &[Value::Text(" \t(\n")]).unwrap();
    assert_eq!(resolved.family, Some(Family::PARENS));
}

#[test]
fn rejects_internal_whitespace_and_empty_delimiters() {
    assert_eq!(
        resolve("add", &[Value::Text("( )")]),
        Err(DispatchError::UnsupportedDelimiter)
    );
    assert_eq!(
        resolve("change", &[Value::Text("  ")]),
        Err(DispatchError::UnsupportedDelimiter)
    );
}

#[test]
fn rejects_a_missing_generic_delimiter() {
    assert_eq!(resolve("add", &[]), Err(DispatchError::MissingDelimiter));
    assert_eq!(resolve("change", &[]), Err(DispatchError::MissingDelimiter));
}

#[test]
fn rejects_multiple_or_non_text_generic_arguments() {
    assert_eq!(
        resolve("add", &[Value::Text("("), Value::Text(")")]),
        Err(DispatchError::InvalidDelimiter)
    );
    assert_eq!(
        resolve("add", &[Value::Other]),
        Err(DispatchError::InvalidDelimiter)
    );
}

#[test]
fn rejects_unsupported_delimiter_tokens() {
    for token in ["()", "<>", "|", "\\", "::", "text"] {
        assert_eq!(
            resolve("add", &[Value::Text(token)]),
            Err(DispatchError::UnsupportedDelimiter),
            "{token}"
        );
    }
}

#[test]
fn fixed_commands_resolve_without_arguments() {
    for family in Family::ALL {
        let add = COMMANDS
            .iter()
            .find(|command| command.kind == CommandKind::FixedAdd(family))
            .copied()
            .unwrap();
        assert_eq!(
            resolve(add.id, &[]).unwrap(),
            ResolvedCommand {
                operation: Operation::Add,
                family: Some(family),
            }
        );
        let change = COMMANDS
            .iter()
            .find(|command| command.kind == CommandKind::FixedChange(family))
            .copied()
            .unwrap();
        assert_eq!(
            resolve(change.id, &[]).unwrap(),
            ResolvedCommand {
                operation: Operation::Change,
                family: Some(family),
            }
        );
    }
    let delete = COMMANDS
        .iter()
        .find(|command| command.kind == CommandKind::Delete)
        .copied()
        .unwrap();
    assert_eq!(
        resolve(delete.id, &[]).unwrap(),
        ResolvedCommand {
            operation: Operation::Delete,
            family: None,
        }
    );
}

#[test]
fn fixed_commands_reject_every_argument() {
    for command in &COMMANDS {
        if matches!(
            command.kind,
            CommandKind::GenericAdd | CommandKind::GenericChange
        ) {
            continue;
        }
        assert_eq!(
            resolve(command.id, &[Value::Text("(")]),
            Err(DispatchError::UnexpectedArgument),
            "{}",
            command.id
        );
        assert_eq!(
            resolve(command.id, &[Value::Other]),
            Err(DispatchError::UnexpectedArgument),
            "{}",
            command.id
        );
    }
}

#[test]
fn rejects_an_unknown_command() {
    assert_eq!(resolve("missing", &[]), Err(DispatchError::UnknownCommand));
}

#[test]
fn registers_commands_in_fixed_order() {
    let ids: Vec<_> = COMMANDS.iter().map(|command| command.id).collect();
    assert_eq!(
        ids,
        vec![
            "add",
            "change",
            "add-parens",
            "change-parens",
            "add-brackets",
            "change-brackets",
            "add-braces",
            "change-braces",
            "add-angles",
            "change-angles",
            "add-double-quotes",
            "change-double-quotes",
            "add-single-quotes",
            "change-single-quotes",
            "add-backticks",
            "change-backticks",
            "delete",
        ]
    );
    let unique: BTreeSet<_> = ids.iter().copied().collect();
    assert_eq!(unique.len(), COMMANDS.len());
}

#[test]
fn default_keymaps_cover_each_family_opening_token() {
    assert_eq!(DEFAULT_KEYMAPS.len(), 15);
    for family in Family::ALL {
        let add = COMMANDS
            .iter()
            .find(|command| command.kind == CommandKind::FixedAdd(family))
            .copied()
            .unwrap();
        let add_key = format!("<leader>u{}", key_token(family.open()));
        assert!(DEFAULT_KEYMAPS
            .iter()
            .any(|keymap| keymap.command == add.id && keymap.keys == add_key));
        let change = COMMANDS
            .iter()
            .find(|command| command.kind == CommandKind::FixedChange(family))
            .copied()
            .unwrap();
        let change_key = format!("<leader>U{}", key_token(family.open()));
        assert!(DEFAULT_KEYMAPS
            .iter()
            .any(|keymap| keymap.command == change.id && keymap.keys == change_key));
    }
    let delete = COMMANDS
        .iter()
        .find(|command| command.kind == CommandKind::Delete)
        .copied()
        .unwrap();
    assert!(DEFAULT_KEYMAPS
        .iter()
        .any(|keymap| keymap.command == delete.id && keymap.keys == "<leader>ud"));
    for keymap in &DEFAULT_KEYMAPS {
        assert!(COMMANDS.iter().any(|command| command.id == keymap.command));
    }
}

#[test]
fn maps_text_arguments_and_marks_non_text_values() {
    let resolved = crate::dispatch("add", &[Argument::Text(" ( ".to_string())]).unwrap();
    assert_eq!(resolved.family, Some(Family::PARENS));
    let error = crate::dispatch("add", &[Argument::Null]).unwrap_err();
    assert_eq!(error.message, "Surround: expected one delimiter argument");
}

#[test]
fn formats_single_and_multiple_keymap_warnings() {
    let single = crate::KeymapFailures {
        count: 1,
        first: "<leader>u(",
    };
    assert_eq!(
        single.warning(),
        "Surround: failed to bind 1 keymap; first: <leader>u("
    );
    let multiple = crate::KeymapFailures {
        count: 16,
        first: "<leader>u(",
    };
    assert_eq!(
        multiple.warning(),
        "Surround: failed to bind 16 keymaps; first: <leader>u("
    );
}

fn key_token(token: &str) -> &str {
    if token == "<" {
        "<lt>"
    } else {
        token
    }
}
