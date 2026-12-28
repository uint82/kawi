use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Edit, Error, Event, Position};
use kawi_plugin_sdk::{
    editor_commands, editor_keymaps, editor_read, editor_write, INTERNAL_ERROR, INVALID_PARAMS,
};

const PROTOCOL_VERSION: u32 = 1;
const COMMAND_ID: &str = "toggle";
const KEYMAP_KEYS: &str = "<F5>";

struct Plugin;

impl Guest for Plugin {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != PROTOCOL_VERSION {
            return Err(error("unsupported host protocol version"));
        }
        let registered = editor_commands::register(&editor_commands::CommandSpec {
            id: COMMAND_ID.to_string(),
            title: "Toggle character".to_string(),
            description: Some("Toggle the case of the character under the cursor".to_string()),
            aliases: Vec::new(),
        })?;
        editor_keymaps::set(&editor_keymaps::KeymapSpec {
            mode: editor_keymaps::KeyMode::Normal,
            keys: KEYMAP_KEYS.to_string(),
            command: registered.name,
            description: Some("Toggle character under the cursor".to_string()),
        })?;
        Ok(())
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        if id != COMMAND_ID {
            return Err(error("unknown command"));
        }
        toggle_at_cursor()?;
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

fn toggle_at_cursor() -> Result<(), Error> {
    let state = editor_read::get_state(false)?;
    let range = editor_read::get_lines(state.cursor.line, 1)?;
    let line = range
        .lines
        .first()
        .ok_or_else(|| error("cursor line is missing"))?;
    let column = usize::try_from(state.cursor.byte_column)
        .map_err(|_| plugin_error(INTERNAL_ERROR, "cursor column exceeds usize"))?;
    let current = line
        .get(column..)
        .and_then(|text| text.chars().next())
        .ok_or_else(|| error("no character under cursor"))?;
    let replacement = toggled_character(current)?;
    let end_column = state
        .cursor
        .byte_column
        .checked_add(character_width(current)?)
        .ok_or_else(|| plugin_error(INTERNAL_ERROR, "cursor column overflow"))?;
    editor_write::apply_edit(
        state.buffer,
        state.revision,
        &[Edit {
            start: Position {
                line: state.cursor.line,
                byte_column: state.cursor.byte_column,
            },
            end: Position {
                line: state.cursor.line,
                byte_column: end_column,
            },
            text: replacement,
        }],
    )?;
    Ok(())
}

fn toggled_character(character: char) -> Result<String, Error> {
    if character.is_ascii_lowercase() {
        Ok(character.to_ascii_uppercase().to_string())
    } else if character.is_ascii_uppercase() {
        Ok(character.to_ascii_lowercase().to_string())
    } else {
        Err(error("character under cursor has no case"))
    }
}

fn character_width(character: char) -> Result<u32, Error> {
    u32::try_from(character.len_utf8())
        .map_err(|_| plugin_error(INTERNAL_ERROR, "character width exceeds u32"))
}

fn error(message: &str) -> Error {
    plugin_error(INVALID_PARAMS, message)
}

fn plugin_error(code: i32, message: &str) -> Error {
    Error {
        code,
        message: message.to_string(),
        capability: None,
    }
}

kawi_plugin_sdk::export!(Plugin);

impl CallbackGuest for Plugin {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}
