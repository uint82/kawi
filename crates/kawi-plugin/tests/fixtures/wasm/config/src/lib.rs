use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event, SettingValue};
use kawi_plugin_sdk::{config_read, editor_execute, ui_message};
use wasi::cli::{environment, stderr, stdin, stdout};
use wasi::clocks::{monotonic_clock, wall_clock};
use wasi::io::streams::StreamError;
use wasi::random::random;

const PROTOCOL_VERSION: u32 = 1;
const INVALID_PARAMS: i32 = -32602;

struct Config;

impl Guest for Config {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol == PROTOCOL_VERSION {
            Ok(())
        } else {
            Err(error(INVALID_PARAMS, "unsupported host protocol version"))
        }
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            "read" => read_setting(),
            "list" => list_settings(),
            "execute" => execute_command(),
            "commands" => list_commands(),
            "clock" => clock(),
            "random" => random_probe(),
            "cli" => cli_environment(),
            "stdin" => stdin_probe(),
            "output" => write_output(),
            _ => Err(error(INVALID_PARAMS, "unknown command")),
        }
    }

    async fn on_event(_event: Event) {}
}

fn clock() -> Result<Argument, Error> {
    let mono = monotonic_clock::now();
    let mono_res = monotonic_clock::resolution();
    let wall = wall_clock::now();
    let wall_res = wall_clock::resolution();
    Ok(Argument::Text(format!(
        "mono={mono} mono_res={mono_res} wall_secs={} wall_ns={} wall_res_secs={} wall_res_ns={}",
        wall.seconds, wall.nanoseconds, wall_res.seconds, wall_res.nanoseconds
    )))
}

fn random_probe() -> Result<Argument, Error> {
    let value = random::get_random_u64();
    let bytes = random::get_random_bytes(16);
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(Argument::Text(format!("{value:016x} {hex}")))
}

fn cli_environment() -> Result<Argument, Error> {
    let args = environment::get_arguments().len();
    let env = environment::get_environment().len();
    Ok(Argument::Text(format!("args={args} env={env}")))
}

fn stdin_probe() -> Result<Argument, Error> {
    match stdin::get_stdin().blocking_read(1) {
        Err(StreamError::Closed) => Ok(Argument::Text("closed".to_string())),
        Ok(bytes) => Err(error(
            INVALID_PARAMS,
            &format!("unexpected stdin bytes: {}", bytes.len()),
        )),
        Err(StreamError::LastOperationFailed(error)) => {
            Err(self::error(INVALID_PARAMS, &error.to_string()))
        }
    }
}

fn write_output() -> Result<Argument, Error> {
    let stream = stdout::get_stdout();
    for _ in 0..70 {
        let mut line = "x".repeat(1000);
        line.push('\n');
        stream
            .blocking_write_and_flush(line.as_bytes())
            .map_err(|failure| error(INVALID_PARAMS, &format!("stdout failed: {failure}")))?;
    }
    stderr::get_stderr()
        .blocking_write_and_flush(b"stderr-line\n")
        .map_err(|failure| error(INVALID_PARAMS, &format!("stderr failed: {failure}")))?;
    Ok(Argument::Text("written".to_string()))
}

fn read_setting() -> Result<Argument, Error> {
    let value = config_read::get("size")?.unwrap_or(SettingValue::Text("missing".to_string()));
    message(&value_text(value))
}

fn list_settings() -> Result<Argument, Error> {
    let text = config_read::get_all()?
        .into_iter()
        .map(|setting| format!("{}={}", setting.key, value_text(setting.value)))
        .collect::<Vec<_>>()
        .join(" ");
    message(&text)
}

fn execute_command() -> Result<Argument, Error> {
    editor_execute::execute("mode.insert")?;
    message("executed")
}

fn list_commands() -> Result<Argument, Error> {
    let text = editor_execute::list_commands()?
        .into_iter()
        .map(|command| command.id)
        .collect::<Vec<_>>()
        .join(" ");
    message(&text)
}

fn message(text: &str) -> Result<Argument, Error> {
    ui_message::message(text)?;
    Ok(Argument::Null)
}

fn value_text(value: SettingValue) -> String {
    match value {
        SettingValue::Boolean(value) => value.to_string(),
        SettingValue::Integer(value) => value.to_string(),
        SettingValue::Float(value) => value.to_string(),
        SettingValue::Text(value) => value,
    }
}

fn error(code: i32, message: &str) -> Error {
    Error {
        code,
        message: message.to_string(),
        capability: None,
    }
}

kawi_plugin_sdk::export!(Config);

impl CallbackGuest for Config {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}
