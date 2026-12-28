use std::sync::Mutex;
use std::time::Duration;

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{Callback, Guest as CallbackGuest};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Edit, Error, Event, Position};
use kawi_plugin_sdk::{
    editor_read, editor_schedule, editor_write, ui_message, ui_overlay, ui_prompt, INVALID_PARAMS,
    PLUGIN_ERROR,
};

const PROTOCOL_VERSION: u32 = 1;
const SLOW_DELAY: Duration = Duration::from_millis(80);
const LONG_DELAY: Duration = Duration::from_millis(1500);

static OVERLAY: Mutex<Option<u64>> = Mutex::new(None);

struct Plugin;

impl Guest for Plugin {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol != PROTOCOL_VERSION {
            return Err(error("unsupported host protocol version"));
        }
        Ok(())
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            "wrap" => wrap()?,
            "slow-wrap" => {
                std::thread::sleep(SLOW_DELAY);
                wrap()?;
            }
            "delay" => std::thread::sleep(SLOW_DELAY),
            "long" => std::thread::sleep(LONG_DELAY),
            "fail" => return Err(plugin_error("wrap failed")),
            "notice" => ui_message::message("notice")?,
            "timer" => {
                editor_schedule::after(2000, Some("timer-tick"))?;
            }
            "confirm" => confirm().await?,
            "overlay" => overlay().await?,
            _ => return Err(error("unknown command")),
        }
        Ok(Argument::Null)
    }

    async fn on_event(_event: Event) {}
}

fn wrap() -> Result<(), Error> {
    let state = editor_read::get_state(false)?;
    let range = editor_read::get_lines(state.cursor.line, 1)?;
    let line = range
        .lines
        .first()
        .ok_or_else(|| error("cursor line is missing"))?;
    let (start, end) =
        word_range(line, state.cursor.byte_column).ok_or_else(|| error("no word under cursor"))?;
    let edit = Edit {
        start: Position {
            line: state.cursor.line,
            byte_column: column(start)?,
        },
        end: Position {
            line: state.cursor.line,
            byte_column: column(end)?,
        },
        text: format!("({})", &line[start..end]),
    };
    editor_write::apply_edit(state.buffer, state.revision, &[edit])?;
    Ok(())
}

async fn confirm() -> Result<(), Error> {
    let outcome = ui_prompt::confirm("Continue".to_string(), None).await?;
    let text = match outcome {
        ui_prompt::PromptOutcome::Confirmed(true) => "confirmed",
        _ => "canceled",
    };
    ui_message::message(text)?;
    Ok(())
}

async fn overlay() -> Result<(), Error> {
    let opened = ui_overlay::open(&ui_overlay::OverlayOpenParams {
        title: "Overlay".to_string(),
        status: None,
        anchor: ui_overlay::OverlayAnchor::Center,
        width: Some(20),
        height: Some(4),
        focus: true,
        selected: None,
        scroll: None,
        lines: vec![ui_overlay::OverlayLine {
            spans: vec![ui_overlay::OverlaySpan {
                text: "waiting".to_string(),
                style: None,
            }],
        }],
    })?;
    *OVERLAY
        .lock()
        .map_err(|_| plugin_error("overlay state poisoned"))? = Some(opened.overlay);
    let event = ui_overlay::wait(opened.overlay).await?;
    let text = match event {
        ui_overlay::OverlayEvent::Key(key) => match key.key {
            ui_overlay::Key::Character(character) => format!("overlay key:{character}"),
            _ => "overlay key".to_string(),
        },
        ui_overlay::OverlayEvent::Paste(text) => format!("overlay paste:{text}"),
        ui_overlay::OverlayEvent::Closed(_) => "overlay closed".to_string(),
    };
    ui_message::message(&text)?;
    Ok(())
}

fn word_range(line: &str, column: u32) -> Option<(usize, usize)> {
    let offset = usize::try_from(column).ok()?;
    let mut start = line
        .char_indices()
        .find(|(index, character)| *index >= offset && is_word(*character))?
        .0;
    for (index, character) in line[..start].char_indices().rev() {
        if !is_word(character) {
            break;
        }
        start = index;
    }
    let end = line[start..]
        .char_indices()
        .find(|(_, character)| !is_word(*character))
        .map_or(line.len(), |(index, _)| start + index);
    Some((start, end))
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn column(value: usize) -> Result<u32, Error> {
    u32::try_from(value).map_err(|_| plugin_error("word column exceeds u32"))
}

fn error(message: &str) -> Error {
    plugin_error_code(INVALID_PARAMS, message)
}

fn plugin_error(message: &str) -> Error {
    plugin_error_code(PLUGIN_ERROR, message)
}

fn plugin_error_code(code: i32, message: &str) -> Error {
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
