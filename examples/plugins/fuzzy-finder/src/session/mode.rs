use crate::adapter::Framing;
use crate::grep::GrepState;
use crate::session::state::{MoveDirection, Paint, SessionState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Files,
    Grep,
}

pub enum ModeState {
    Files(SessionState),
    Grep(GrepState),
}

impl ModeState {
    pub fn new(mode: Mode) -> Self {
        match mode {
            Mode::Files => Self::Files(SessionState::new(Framing::Nul)),
            Mode::Grep => Self::Grep(GrepState::new()),
        }
    }

    pub fn is_grep(&self) -> bool {
        matches!(self, Self::Grep(_))
    }

    pub fn files(&self) -> Option<&SessionState> {
        match self {
            Self::Files(state) => Some(state),
            Self::Grep(_) => None,
        }
    }

    pub fn files_mut(&mut self) -> Option<&mut SessionState> {
        match self {
            Self::Files(state) => Some(state),
            Self::Grep(_) => None,
        }
    }

    pub fn grep(&self) -> Option<&GrepState> {
        match self {
            Self::Grep(state) => Some(state),
            Self::Files(_) => None,
        }
    }

    pub fn grep_mut(&mut self) -> Option<&mut GrepState> {
        match self {
            Self::Grep(state) => Some(state),
            Self::Files(_) => None,
        }
    }

    pub fn initial(&self) -> Paint {
        match self {
            Self::Files(state) => state.initial(),
            Self::Grep(state) => state.initial(),
        }
    }

    pub fn attach(&mut self, overlay: u64, height: u32) {
        match self {
            Self::Files(state) => state.attach(overlay, height),
            Self::Grep(state) => state.attach(overlay, height),
        }
    }

    pub fn overlay(&self) -> u64 {
        match self {
            Self::Files(state) => state.overlay(),
            Self::Grep(state) => state.overlay(),
        }
    }

    pub fn handle_text(&mut self, input: &str) -> Option<Paint> {
        match self {
            Self::Files(state) => state.handle_text(input),
            Self::Grep(state) => state.handle_text(input),
        }
    }

    pub fn handle_backspace(&mut self) -> Option<Paint> {
        match self {
            Self::Files(state) => state.handle_backspace(),
            Self::Grep(state) => state.handle_backspace(),
        }
    }

    pub fn handle_clear_query(&mut self) -> Option<Paint> {
        match self {
            Self::Files(state) => state.handle_clear_query(),
            Self::Grep(state) => state.handle_clear_query(),
        }
    }

    pub fn move_selection(&mut self, direction: MoveDirection) -> Paint {
        match self {
            Self::Files(state) => state.move_selection(direction),
            Self::Grep(state) => state.move_selection(direction),
        }
    }

    pub fn handle_output(&mut self, stdout: bool, data: &str, truncated: bool) -> Option<Paint> {
        match self {
            Self::Files(state) => state.handle_output(stdout, data, truncated),
            Self::Grep(state) => state.handle_output(stdout, data, truncated),
        }
    }

    pub fn finish_stream(&mut self) -> Option<Paint> {
        match self {
            Self::Files(state) => state.finish_stream(),
            Self::Grep(state) => state.finish_stream(),
        }
    }
}
