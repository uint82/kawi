use kawi_plugin_sdk::config_read;
use kawi_plugin_sdk::process_jobs::{OpenParams, StdinMode};
use kawi_plugin_sdk::types::{Error, SettingValue};
use kawi_plugin_sdk::INVALID_PARAMS;

const FORMAT_AFTER_SAVE: &str = "format_after_save";
const EDITION: &str = "edition";
const TIMEOUT_MS: &str = "timeout_ms";
const RUSTFMT: &str = "rustfmt";
const WORKSPACE: &str = "$WORKSPACE";

pub struct Settings {
    pub format_after_save: bool,
    pub edition: String,
    pub timeout_ms: u32,
}

pub fn load() -> Result<Settings, Error> {
    let format_after_save = boolean(FORMAT_AFTER_SAVE)?;
    load_fields(format_after_save)
}

pub fn load_after_save() -> Result<Option<Settings>, Error> {
    let format_after_save = boolean(FORMAT_AFTER_SAVE)?;
    if !format_after_save {
        return Ok(None);
    }
    load_fields(format_after_save).map(Some)
}

fn load_fields(format_after_save: bool) -> Result<Settings, Error> {
    Ok(Settings {
        format_after_save,
        edition: text(EDITION)?,
        timeout_ms: timeout_ms()?,
    })
}

fn boolean(key: &str) -> Result<bool, Error> {
    match setting(key)? {
        SettingValue::Boolean(value) => Ok(value),
        _ => Err(invalid_setting(key)),
    }
}

fn text(key: &str) -> Result<String, Error> {
    match setting(key)? {
        SettingValue::Text(value) => Ok(value),
        _ => Err(invalid_setting(key)),
    }
}

fn timeout_ms() -> Result<u32, Error> {
    match setting(TIMEOUT_MS)? {
        SettingValue::Integer(value) => {
            u32::try_from(value).map_err(|_| invalid_setting(TIMEOUT_MS))
        }
        _ => Err(invalid_setting(TIMEOUT_MS)),
    }
}

fn setting(key: &str) -> Result<SettingValue, Error> {
    config_read::get(key)?.ok_or_else(|| invalid_setting(key))
}

fn invalid_setting(key: &str) -> Error {
    Error {
        code: INVALID_PARAMS,
        message: format!("Formatter: invalid setting {key}"),
        capability: None,
    }
}

pub fn build_invocation(settings: &Settings) -> OpenParams {
    OpenParams {
        command: RUSTFMT.to_string(),
        args: vec![
            "--emit".to_string(),
            "stdout".to_string(),
            "--edition".to_string(),
            settings.edition.clone(),
            "--quiet".to_string(),
        ],
        cwd: Some(WORKSPACE.to_string()),
        env: Vec::new(),
        stdin: StdinMode::Pipe,
    }
}
