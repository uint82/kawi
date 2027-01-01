use kawi_plugin_sdk::types::{Error, State};
use kawi_plugin_sdk::{editor_read, error_kind, ErrorKind};

const RUST_LANGUAGE: &str = "rust";
const MAX_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_PATH_BYTES: usize = 32 * 1024;

pub struct BufferSnapshot {
    pub buffer: u64,
    pub revision: u64,
    pub text: String,
}

pub enum Decision {
    Eligible(BufferSnapshot),
    Ineligible(Rejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    NoActiveBuffer,
    NotRust,
    NoPath,
    UnresolvedPath,
    NotWorkspaceFile,
    MissingText,
    TooLarge,
}

impl Rejection {
    pub fn message(self) -> &'static str {
        match self {
            Self::NoActiveBuffer => "Formatter: no active buffer",
            Self::NotRust => "Formatter: buffer is not Rust",
            Self::NoPath => "Formatter: buffer has no file path",
            Self::UnresolvedPath => "Formatter: buffer path is not absolute",
            Self::NotWorkspaceFile => "Formatter: buffer path is not an accessible workspace file",
            Self::MissingText => "Formatter: buffer text is unavailable",
            Self::TooLarge => "Formatter: buffer exceeds the formatter input limit",
        }
    }
}

pub fn evaluate_active_buffer() -> Result<Decision, Error> {
    let state = match editor_read::get_state(true) {
        Ok(state) => state,
        Err(error) if error_kind(&error) == ErrorKind::BufferNotActive => {
            return Ok(Decision::Ineligible(Rejection::NoActiveBuffer));
        }
        Err(error) => return Err(error),
    };
    Ok(match capture(state, is_accessible) {
        Ok(snapshot) => Decision::Eligible(snapshot),
        Err(reason) => Decision::Ineligible(reason),
    })
}

pub fn capture(
    state: State,
    is_accessible: impl FnOnce(&str) -> bool,
) -> Result<BufferSnapshot, Rejection> {
    check(&state, is_accessible)?;
    let text = state.text.ok_or(Rejection::MissingText)?;
    Ok(BufferSnapshot {
        buffer: state.buffer,
        revision: state.revision,
        text,
    })
}

pub fn check(state: &State, is_accessible: impl FnOnce(&str) -> bool) -> Result<(), Rejection> {
    if state.language.as_deref() != Some(RUST_LANGUAGE) {
        return Err(Rejection::NotRust);
    }
    if state.path.is_none() {
        return Err(Rejection::NoPath);
    }
    let resolved = state
        .resolved_path
        .as_deref()
        .ok_or(Rejection::UnresolvedPath)?;
    let path = normalize_absolute(resolved).ok_or(Rejection::UnresolvedPath)?;
    if !is_accessible(&path) {
        return Err(Rejection::NotWorkspaceFile);
    }
    let text = state.text.as_ref().ok_or(Rejection::MissingText)?;
    if text.len() > MAX_BUFFER_BYTES {
        return Err(Rejection::TooLarge);
    }
    Ok(())
}

fn is_accessible(path: &str) -> bool {
    std::fs::metadata(path).is_ok()
}

fn normalize_absolute(path: &str) -> Option<String> {
    if !is_usable_path(path) || !path.starts_with('/') {
        return None;
    }
    Some(normalize_unchecked(path))
}

fn is_usable_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains('\0')
        && !path.contains('\u{fffd}')
}

fn normalize_unchecked(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}
