use crate::keymap::chord::{KeyChord, KeyCodeSpec};
use crate::keymap::registry::PendingPolicy;

const MAX_COUNT_DIGITS: usize = 9;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct InputModifiers {
    pub(super) raw: Vec<KeyChord>,
    count: String,
    register: Option<char>,
    expects_register: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ModifierInput {
    Buffered,
    Invalid,
    Key,
}

impl InputModifiers {
    pub(crate) fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub(crate) fn count_digits(&self) -> &str {
        &self.count
    }

    pub(crate) fn register(&self) -> Option<char> {
        self.register
    }

    pub(super) fn awaits_register(&self) -> bool {
        self.expects_register
    }

    pub(super) fn consume(&mut self, key: KeyChord) -> ModifierInput {
        let Some(character) = plain_character(key) else {
            return ModifierInput::Key;
        };
        if self.expects_register {
            self.raw.push(key);
            if !is_register_name(character) {
                *self = Self::default();
                return ModifierInput::Invalid;
            }
            self.register = Some(character);
            self.expects_register = false;
            return ModifierInput::Buffered;
        }
        if is_count_digit(character, &self.count) {
            self.raw.push(key);
            if self.count.len() < MAX_COUNT_DIGITS {
                self.count.push(character);
            }
            return ModifierInput::Buffered;
        }
        if character == '"' && self.register.is_none() {
            self.raw.push(key);
            self.expects_register = true;
            return ModifierInput::Buffered;
        }
        ModifierInput::Key
    }
}

fn plain_character(chord: KeyChord) -> Option<char> {
    if chord.ctrl || chord.alt {
        return None;
    }
    match chord.code {
        KeyCodeSpec::Char(character) => Some(character),
        _ => None,
    }
}

fn is_count_digit(character: char, count: &str) -> bool {
    match character {
        '1'..='9' => true,
        '0' => !count.is_empty(),
        _ => false,
    }
}

fn is_register_name(name: char) -> bool {
    matches!(name, 'a'..='z' | 'A'..='Z' | '0'..='9' | '"' | '-' | '+' | '*' | '_')
}

pub(super) fn is_cancel_key(key: KeyChord) -> bool {
    key.code == KeyCodeSpec::Esc && !key.ctrl && !key.alt
}

pub(super) fn timed_policy(policy: PendingPolicy) -> bool {
    matches!(
        policy,
        PendingPolicy::TimeoutExact | PendingPolicy::TimeoutFallback
    )
}
