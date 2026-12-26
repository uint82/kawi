use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, CallbackEvent, Guest as CallbackGuest,
};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::types::{VariableScope, VariableTarget};
use kawi_plugin_sdk::{editor_autocmds, editor_variables, ui_message};

const PROTOCOL_VERSION: u32 = 1;
const INVALID_PARAMS: i32 = -32602;

static REGISTRATION: Mutex<Option<u64>> = Mutex::new(None);
static CALLBACKS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static RECORDING: AtomicBool = AtomicBool::new(false);
static FAIL_CALLBACK: AtomicBool = AtomicBool::new(false);

struct Plugin;

impl Guest for Plugin {
    async fn init(host_protocol: u32) -> Result<(), Error> {
        if host_protocol == PROTOCOL_VERSION {
            Ok(())
        } else {
            Err(error("unsupported host protocol version"))
        }
    }

    async fn invoke_command(id: String, args: Vec<Argument>) -> Result<Argument, Error> {
        match id.as_str() {
            "register" => register(false),
            "register-once" => register(true),
            "register-event" => register_event(&args),
            "register-user" => register_user(),
            "record" => record(),
            "remove" => remove(),
            "count" => count(),
            "last" => last(),
            "emit" => emit(),
            "clear" => clear(),
            "fail-callback" => fail_callback(),
            _ => Err(error("unknown command")),
        }
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for Plugin {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        let Callback::Autocmd(callback) = callback else {
            ui_message::message("timer")?;
            return Ok(());
        };
        let text = callback_text(&callback);
        let count = {
            let mut callbacks = CALLBACKS.lock().unwrap();
            callbacks.push(text.clone());
            callbacks.len()
        };
        if RECORDING.load(Ordering::SeqCst) {
            editor_variables::set(plugin_target(), "count", &Argument::Integer(count as i64))?;
            editor_variables::set(plugin_target(), "last", &Argument::Text(text))?;
        }
        if FAIL_CALLBACK.swap(false, Ordering::SeqCst) {
            return Err(error("callback failed"));
        }
        Ok(())
    }
}

fn callback_text(
    callback: &kawi_plugin_sdk::exports::kawi::plugin::callback_handler::AutocmdCallback,
) -> String {
    let registration = callback.registration;
    match &callback.event {
        CallbackEvent::Legacy(Event::BufferChanged(event)) => format!(
            "{registration}:buffer_changed:{}:{}",
            event.buffer, event.revision
        ),
        CallbackEvent::Legacy(Event::BufferOpened(event)) => format!(
            "{registration}:buffer_opened:{}:{}:{}",
            event.buffer,
            option_text(event.path.as_deref()),
            option_text(event.language.as_deref())
        ),
        CallbackEvent::Legacy(Event::FileOpened(event)) => {
            format!("{registration}:file_opened:{}:{}", event.buffer, event.path)
        }
        CallbackEvent::Legacy(Event::BufferClosed(event)) => format!(
            "{registration}:buffer_closed:{}:{}",
            event.buffer,
            option_text(event.path.as_deref())
        ),
        CallbackEvent::Legacy(Event::FileSaved(event)) => format!(
            "{registration}:{}:{}",
            event.buffer,
            option_text(event.path.as_deref())
        ),
        CallbackEvent::Legacy(Event::ModeChanged(event)) => format!(
            "{registration}:mode_changed:{}:{}:{}",
            event.buffer, event.previous, event.next
        ),
        CallbackEvent::Legacy(Event::DiagnosticsChanged(event)) => format!(
            "{registration}:diagnostics_changed:{}:{}:{}",
            option_u64_text(event.buffer),
            event.path,
            event.diagnostics.len()
        ),
        CallbackEvent::Legacy(Event::BufferEnter(event)) => format!(
            "{registration}:buffer_enter:{}:{}",
            event.buffer,
            option_text(event.path.as_deref())
        ),
        CallbackEvent::Legacy(Event::BufferLeave(event)) => format!(
            "{registration}:buffer_leave:{}:{}",
            event.buffer,
            option_text(event.path.as_deref())
        ),
        CallbackEvent::Legacy(Event::WindowEnter(event)) => format!(
            "{registration}:window_enter:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::Legacy(Event::WindowLeave(event)) => format!(
            "{registration}:window_leave:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::Legacy(Event::CursorMoved(event)) => format!(
            "{registration}:cursor_moved:{}:{}:{}",
            event.buffer, event.cursor.line, event.cursor.byte_column
        ),
        CallbackEvent::Legacy(Event::SelectionChanged(event)) => format!(
            "{registration}:selection_changed:{}:{}",
            event.buffer,
            event
                .selection
                .as_ref()
                .map(|selection| format!("{}-{}", selection.start.line, selection.end.byte_column))
                .unwrap_or_else(|| "none".to_string())
        ),
        CallbackEvent::Legacy(Event::FocusGained(event)) => format!(
            "{registration}:focus_gained:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::Legacy(Event::FocusLost(event)) => format!(
            "{registration}:focus_lost:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::WindowCreated(event) => format!(
            "{registration}:window_created:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::WindowClosed(event) => format!(
            "{registration}:window_closed:{}:{}",
            event.window, event.buffer
        ),
        CallbackEvent::LanguageChanged(event) => format!(
            "{registration}:language:{}",
            option_text(event.language.as_deref())
        ),
        CallbackEvent::User(event) => format!(
            "{registration}:user:{}:{}",
            event.name,
            option_text(event.payload.as_deref())
        ),
    }
}

fn option_text(value: Option<&str>) -> &str {
    value.unwrap_or_default()
}

fn option_u64_text(value: Option<u64>) -> String {
    value
        .map(|value| value.to_string())
        .unwrap_or_else(|| "none".to_string())
}

fn plugin_target() -> VariableTarget {
    VariableTarget {
        scope: VariableScope::Plugin,
        buffer: None,
        window: None,
    }
}

fn register_event(args: &[Argument]) -> Result<Argument, Error> {
    let event = text_argument(args, 0).ok_or_else(|| error("missing event"))?;
    let pattern = match args.get(1) {
        None | Some(Argument::Null) => None,
        Some(Argument::Text(pattern)) if !pattern.is_empty() => Some(pattern.clone()),
        Some(Argument::Text(_)) => None,
        _ => return Err(error("pattern must be text")),
    };
    let once = match args.get(2) {
        None | Some(Argument::Null) => false,
        Some(Argument::Boolean(once)) => *once,
        _ => return Err(error("once must be boolean")),
    };
    let registered = editor_autocmds::register(&editor_autocmds::AutocmdSpec {
        event,
        pattern,
        buffer: None,
        once,
    })?;
    *REGISTRATION.lock().unwrap() = Some(registered.id);
    Ok(Argument::Text(registered.id.to_string()))
}

fn record() -> Result<Argument, Error> {
    CALLBACKS.lock().unwrap().clear();
    RECORDING.store(true, Ordering::SeqCst);
    editor_variables::set(plugin_target(), "count", &Argument::Integer(0))?;
    editor_variables::set(plugin_target(), "last", &Argument::Text(String::new()))?;
    ui_message::message("recording")?;
    Ok(Argument::Null)
}

fn text_argument(args: &[Argument], index: usize) -> Option<String> {
    match args.get(index) {
        Some(Argument::Text(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn register(once: bool) -> Result<Argument, Error> {
    let registered = editor_autocmds::register(&editor_autocmds::AutocmdSpec {
        event: "file_saved".to_string(),
        pattern: Some("*.rs".to_string()),
        buffer: None,
        once,
    })?;
    *REGISTRATION.lock().unwrap() = Some(registered.id);
    ui_message::message(&registered.id.to_string())?;
    Ok(Argument::Text(registered.id.to_string()))
}

fn register_user() -> Result<Argument, Error> {
    let registered = editor_autocmds::register(&editor_autocmds::AutocmdSpec {
        event: "user".to_string(),
        pattern: Some("custom".to_string()),
        buffer: None,
        once: false,
    })?;
    *REGISTRATION.lock().unwrap() = Some(registered.id);
    ui_message::message(&registered.id.to_string())?;
    Ok(Argument::Text(registered.id.to_string()))
}

fn remove() -> Result<Argument, Error> {
    let id = REGISTRATION
        .lock()
        .unwrap()
        .take()
        .ok_or_else(|| error("autocmd is not registered"))?;
    editor_autocmds::remove(id)?;
    ui_message::message("removed")?;
    Ok(Argument::Null)
}

fn count() -> Result<Argument, Error> {
    let count = CALLBACKS.lock().unwrap().len();
    ui_message::message(&count.to_string())?;
    Ok(Argument::Text(count.to_string()))
}

fn last() -> Result<Argument, Error> {
    let last = CALLBACKS
        .lock()
        .unwrap()
        .last()
        .cloned()
        .unwrap_or_default();
    ui_message::message(&last)?;
    Ok(Argument::Text(last))
}

fn emit() -> Result<Argument, Error> {
    editor_autocmds::emit_user_event("custom", Some("data"))?;
    Ok(Argument::Null)
}

fn fail_callback() -> Result<Argument, Error> {
    FAIL_CALLBACK.store(true, Ordering::SeqCst);
    Ok(Argument::Text("armed".to_string()))
}

fn clear() -> Result<Argument, Error> {
    editor_autocmds::clear()?;
    *REGISTRATION.lock().unwrap() = None;
    ui_message::message("cleared")?;
    Ok(Argument::Null)
}

fn error(message: &str) -> Error {
    Error {
        code: INVALID_PARAMS,
        message: message.to_string(),
        capability: None,
    }
}

kawi_plugin_sdk::export!(Plugin);
