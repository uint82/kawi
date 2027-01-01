pub mod config;
mod eligibility;

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::{
    editor_autocmds, editor_commands, ui_message, INTERNAL_ERROR, INVALID_PARAMS,
};

use eligibility::Decision;

const HOST_PROTOCOL: u32 = 1;
const COMMAND_ID: &str = "format-buffer";
const COMMAND_NAME: &str = "formatter.format-buffer";
const COMMAND_TITLE: &str = "Format Buffer";
const COMMAND_DESCRIPTION: &str = "Format the active buffer with rustfmt";
const UNKNOWN_COMMAND_MESSAGE: &str = "Formatter: unknown command";
const UNEXPECTED_ARGUMENT_MESSAGE: &str = "Formatter: unexpected argument";
const UNEXPECTED_REGISTRATION_MESSAGE: &str = "Formatter: unexpected command registration";
const AUTOCOMMANDS: [&str; 4] = [
    "buffer_changed",
    "file_saved",
    "buffer_enter",
    "buffer_closed",
];

struct Formatter;

impl Guest for Formatter {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != HOST_PROTOCOL {
            return Err(error(
                INVALID_PARAMS,
                format!("Formatter: unsupported host protocol: {host_protocol}"),
            ));
        }
        register_command()?;
        register_autocmds()
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        if id != COMMAND_ID {
            return Err(error(INVALID_PARAMS, UNKNOWN_COMMAND_MESSAGE));
        }
        if !args.is_empty() {
            return Err(error(INVALID_PARAMS, UNEXPECTED_ARGUMENT_MESSAGE));
        }
        format_buffer()?;
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for Formatter {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}

fn register_command() -> Result<(), Error> {
    let registered = editor_commands::register(&editor_commands::CommandSpec {
        id: COMMAND_ID.to_string(),
        title: COMMAND_TITLE.to_string(),
        description: Some(COMMAND_DESCRIPTION.to_string()),
        aliases: Vec::new(),
    })?;
    if registered.id != COMMAND_ID || registered.name != COMMAND_NAME {
        return Err(error(INTERNAL_ERROR, UNEXPECTED_REGISTRATION_MESSAGE));
    }
    Ok(())
}

fn register_autocmds() -> Result<(), Error> {
    for event in AUTOCOMMANDS {
        editor_autocmds::register(&editor_autocmds::AutocmdSpec {
            event: event.to_string(),
            pattern: None,
            buffer: None,
            once: false,
        })?;
    }
    Ok(())
}

fn format_buffer() -> Result<(), Error> {
    match eligibility::evaluate_active_buffer()? {
        Decision::Eligible => {
            config::load()?;
            Ok(())
        }
        Decision::Ineligible(reason) => ui_message::message(reason.message()),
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

kawi_plugin_sdk::export!(Formatter);
