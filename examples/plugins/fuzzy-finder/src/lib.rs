use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::{editor_commands, editor_keymaps, ui_message, INVALID_PARAMS};

pub mod adapter;
pub mod candidates;
pub mod display;
pub mod filter;
pub mod fzy;
pub mod parser;
pub mod query;
pub mod session;
pub mod target;

const COMMAND_ID: &str = "find-files";
const COMMAND_NAME: &str = "fuzzy-finder.find-files";
const COMMAND_TITLE: &str = "Find Files";
const COMMAND_DESCRIPTION: &str = "Find workspace files by name";
const KEYMAP_KEYS: &str = "<leader>pf";
const NOT_IMPLEMENTED: &str = "Find Files is not implemented yet";

struct FuzzyFinder;

impl Guest for FuzzyFinder {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != 1 {
            return Err(error(format!("unsupported host protocol: {host_protocol}")));
        }
        let command = register_command()?;
        if let Err(error) = bind_find_files(&command) {
            // The command still works from the command line, so a missing
            // shortcut should not take the whole plugin down.
            ui_message::message(&error.message)?;
        }
        Ok(())
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        if id != COMMAND_ID {
            return Err(error(format!("unknown command: {id}")));
        }
        ui_message::message(NOT_IMPLEMENTED)?;
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for FuzzyFinder {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}

fn register_command() -> Result<String, Error> {
    let registered = editor_commands::register(&editor_commands::CommandSpec {
        id: COMMAND_ID.to_string(),
        title: COMMAND_TITLE.to_string(),
        description: Some(COMMAND_DESCRIPTION.to_string()),
        aliases: Vec::new(),
    })?;
    if registered.name != COMMAND_NAME {
        return Err(error(format!(
            "unexpected command name: {}",
            registered.name
        )));
    }
    Ok(registered.name)
}

fn bind_find_files(command: &str) -> Result<(), Error> {
    editor_keymaps::set(&editor_keymaps::KeymapSpec {
        mode: editor_keymaps::KeyMode::Normal,
        keys: KEYMAP_KEYS.to_string(),
        command: command.to_string(),
        description: Some(COMMAND_TITLE.to_string()),
    })?;
    Ok(())
}

fn error(message: String) -> Error {
    Error {
        code: INVALID_PARAMS,
        message,
        capability: None,
    }
}

kawi_plugin_sdk::export!(FuzzyFinder);
