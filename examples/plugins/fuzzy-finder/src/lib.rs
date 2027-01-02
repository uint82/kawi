use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::{editor_commands, editor_keymaps, ui_message, INVALID_PARAMS};

pub mod adapter;
pub mod candidates;
pub mod display;
pub mod filter;
pub mod fzy;
pub mod grep;
pub mod parser;
pub mod query;
pub(crate) mod replace;
pub mod session;
pub mod target;

const FIND_FILES_ID: &str = "find-files";
const FIND_FILES_NAME: &str = "fuzzy-finder.find-files";
const FIND_FILES_TITLE: &str = "Find Files";
const FIND_FILES_DESCRIPTION: &str = "Find workspace files by name";
const FIND_FILES_KEYS: &str = "<leader>pf";
const LIVE_GREP_ID: &str = "live-grep";
const LIVE_GREP_NAME: &str = "fuzzy-finder.live-grep";
const LIVE_GREP_TITLE: &str = "Live Grep";
const LIVE_GREP_DESCRIPTION: &str = "Search workspace files for a pattern";
const LIVE_GREP_KEYS: &str = "<leader>pg";

struct FuzzyFinder;

impl Guest for FuzzyFinder {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != 1 {
            return Err(error(format!("unsupported host protocol: {host_protocol}")));
        }
        register_finder_commands()?;
        Ok(())
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            FIND_FILES_ID => session::run().await?,
            LIVE_GREP_ID => session::run_grep().await?,
            _ => return Err(error(format!("unknown command: {id}"))),
        }
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for FuzzyFinder {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}

fn register_finder_commands() -> Result<(), Error> {
    let find = register_command(
        FIND_FILES_ID,
        FIND_FILES_NAME,
        FIND_FILES_TITLE,
        FIND_FILES_DESCRIPTION,
    )?;
    let grep = register_command(
        LIVE_GREP_ID,
        LIVE_GREP_NAME,
        LIVE_GREP_TITLE,
        LIVE_GREP_DESCRIPTION,
    )?;
    for (keys, command, title) in [
        (FIND_FILES_KEYS, find.as_str(), FIND_FILES_TITLE),
        (LIVE_GREP_KEYS, grep.as_str(), LIVE_GREP_TITLE),
    ] {
        if let Err(error) = bind_keymap(keys, command, title) {
            ui_message::message(&error.message)?;
        }
    }
    Ok(())
}

fn register_command(
    id: &str,
    expected_name: &str,
    title: &str,
    description: &str,
) -> Result<String, Error> {
    let registered = editor_commands::register(&editor_commands::CommandSpec {
        id: id.to_string(),
        title: title.to_string(),
        description: Some(description.to_string()),
        aliases: Vec::new(),
    })?;
    if registered.name != expected_name {
        return Err(error(format!(
            "unexpected command name: {}",
            registered.name
        )));
    }
    Ok(registered.name)
}

fn bind_keymap(keys: &str, command: &str, title: &str) -> Result<(), Error> {
    editor_keymaps::set(&editor_keymaps::KeymapSpec {
        mode: editor_keymaps::KeyMode::Normal,
        keys: keys.to_string(),
        command: command.to_string(),
        description: Some(title.to_string()),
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
