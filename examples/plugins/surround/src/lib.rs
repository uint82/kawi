pub mod delimiter;
pub mod pair;
pub mod plan;
pub mod session;
pub mod target;

use delimiter::{
    Command, DispatchError, Keymap, ResolvedCommand, Value, COMMANDS, DEFAULT_KEYMAPS,
};
use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::{
    editor_commands, editor_keymaps, ui_message, INTERNAL_ERROR, INVALID_PARAMS,
};

const COMMAND_PREFIX: &str = "surround.";
const HOST_PROTOCOL: u32 = 1;
const UNKNOWN_COMMAND_MESSAGE: &str = "Surround: unknown command";
const MISSING_DELIMITER_MESSAGE: &str = "Surround: missing delimiter argument";
const INVALID_DELIMITER_MESSAGE: &str = "Surround: expected one delimiter argument";
const UNSUPPORTED_DELIMITER_MESSAGE: &str = "Surround: unsupported delimiter";
const UNEXPECTED_ARGUMENT_MESSAGE: &str = "Surround: unexpected argument";
const INVALID_KEYMAP_MESSAGE: &str = "Surround: invalid keymap command";
const UNEXPECTED_REGISTRATION_MESSAGE: &str = "Surround: unexpected command registration";
const UNSUPPORTED_MODE_MESSAGE: &str = "Surround: unsupported mode";
const NO_WORD_MESSAGE: &str = "Surround: no word under cursor";
const EMPTY_SELECTION_MESSAGE: &str = "Surround: no content selected";
const NO_PAIR_MESSAGE: &str = "Surround: no matching delimiter pair";
const SAME_FAMILY_MESSAGE: &str = "Surround: pair already uses that delimiter";
const STALE_REVISION_MESSAGE: &str = "Surround: buffer changed before the edit";
const CAPABILITY_DENIED_MESSAGE: &str = "Surround: required editor permission was denied";
const INVALID_READ_MESSAGE: &str = "Surround: invalid or oversized editor read";
const CONTROL_PROBE_MESSAGE: &str = "Surround: cursor control check failed";
const WRITE_FAILED_MESSAGE: &str = "Surround: could not apply the edit";
const RESTORE_FAILED_MESSAGE: &str = "Surround: applied, but restoration failed";
const INVALID_PLAN_MESSAGE: &str = "Surround: could not build the edit";

struct Surround;

impl Guest for Surround {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != HOST_PROTOCOL {
            return Err(error(
                INVALID_PARAMS,
                format!("unsupported host protocol: {host_protocol}"),
            ));
        }
        let command_names = register_commands()?;
        if let Some(failures) = bind_keymaps(&command_names)? {
            ui_message::message(&failures.warning())?;
        }
        Ok(())
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        let resolved = dispatch(&id, &args)?;
        session::run(resolved)?;
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for Surround {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}

fn register_commands() -> Result<Vec<String>, Error> {
    let mut names = Vec::with_capacity(COMMANDS.len());
    for command in COMMANDS {
        let registered = editor_commands::register(&editor_commands::CommandSpec {
            id: command.id.to_string(),
            title: command.title(),
            description: Some(command.description()),
            aliases: Vec::new(),
        })?;
        if registered.id != command.id || registered.name != command_name(command) {
            return Err(error(INTERNAL_ERROR, UNEXPECTED_REGISTRATION_MESSAGE));
        }
        names.push(registered.name);
    }
    Ok(names)
}

fn bind_keymaps(command_names: &[String]) -> Result<Option<KeymapFailures>, Error> {
    let mut failures = None;
    for mode in [
        editor_keymaps::KeyMode::Normal,
        editor_keymaps::KeyMode::Visual,
    ] {
        for keymap in DEFAULT_KEYMAPS {
            if !bind_keymap(mode, keymap, command_names)? {
                let record = failures.get_or_insert(KeymapFailures {
                    count: 0,
                    first: keymap.keys,
                });
                record.count += 1;
            }
        }
    }
    Ok(failures)
}

fn bind_keymap(
    mode: editor_keymaps::KeyMode,
    keymap: Keymap,
    command_names: &[String],
) -> Result<bool, Error> {
    let Some(index) = command_index(keymap) else {
        return Err(error(INTERNAL_ERROR, INVALID_KEYMAP_MESSAGE));
    };
    let Some(command) = COMMANDS.get(index).copied() else {
        return Err(error(INTERNAL_ERROR, INVALID_KEYMAP_MESSAGE));
    };
    let Some(name) = command_names.get(index) else {
        return Err(error(INTERNAL_ERROR, INVALID_KEYMAP_MESSAGE));
    };
    let spec = editor_keymaps::KeymapSpec {
        mode,
        keys: keymap.keys.to_string(),
        command: name.clone(),
        description: Some(command.title()),
    };
    Ok(editor_keymaps::set(&spec).is_ok())
}

fn command_index(keymap: Keymap) -> Option<usize> {
    COMMANDS
        .iter()
        .position(|command| command.id == keymap.command)
}

fn command_name(command: Command) -> String {
    format!("{COMMAND_PREFIX}{}", command.id)
}

fn dispatch(id: &str, args: &[Argument]) -> Result<ResolvedCommand, Error> {
    let values: Vec<Value<'_>> = args
        .iter()
        .map(|argument| match argument {
            Argument::Text(text) => Value::Text(text),
            _ => Value::Other,
        })
        .collect();
    delimiter::resolve(id, &values).map_err(dispatch_error)
}

fn dispatch_error(failure: DispatchError) -> Error {
    let message = match failure {
        DispatchError::UnknownCommand => UNKNOWN_COMMAND_MESSAGE,
        DispatchError::MissingDelimiter => MISSING_DELIMITER_MESSAGE,
        DispatchError::InvalidDelimiter => INVALID_DELIMITER_MESSAGE,
        DispatchError::UnsupportedDelimiter => UNSUPPORTED_DELIMITER_MESSAGE,
        DispatchError::UnexpectedArgument => UNEXPECTED_ARGUMENT_MESSAGE,
    };
    error(INVALID_PARAMS, message)
}

struct KeymapFailures {
    count: usize,
    first: &'static str,
}

impl KeymapFailures {
    fn warning(&self) -> String {
        let keymaps = if self.count == 1 { "keymap" } else { "keymaps" };
        format!(
            "Surround: failed to bind {} {keymaps}; first: {}",
            self.count, self.first
        )
    }
}

fn error(code: i32, message: impl Into<String>) -> Error {
    Error {
        code,
        message: message.into(),
        capability: None,
    }
}

#[cfg(test)]
mod tests;

kawi_plugin_sdk::export!(Surround);
