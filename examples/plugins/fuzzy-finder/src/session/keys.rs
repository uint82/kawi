use kawi_plugin_sdk::ui_overlay::{Key, KeyEvent, KeyModifier};

use super::state::MoveDirection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    Text(String),
    Backspace,
    ClearQuery,
    Move(MoveDirection),
    ToggleMark,
    Replace,
    ReplaceAll,
    Accept,
    Close,
    Ignore,
}

pub fn action_for(event: KeyEvent) -> InputAction {
    if has_control_shortcut(&event) {
        if let Key::Character(character) = event.key {
            match character.to_ascii_lowercase() {
                'u' => return InputAction::ClearQuery,
                'p' => return InputAction::Move(MoveDirection::Up),
                'n' => return InputAction::Move(MoveDirection::Down),
                'r' => return InputAction::Replace,
                'a' => return InputAction::ReplaceAll,
                'c' => return InputAction::Close,
                _ => {}
            }
        }
    }
    match event.key {
        Key::Enter if !blocks_text(&event.modifiers) => InputAction::Accept,
        Key::Escape => InputAction::Close,
        Key::Backspace if !blocks_alt(&event.modifiers) => InputAction::Backspace,
        Key::Up => InputAction::Move(MoveDirection::Up),
        Key::Down => InputAction::Move(MoveDirection::Down),
        Key::PageUp => InputAction::Move(MoveDirection::PageUp),
        Key::PageDown => InputAction::Move(MoveDirection::PageDown),
        Key::Tab if !blocks_text(&event.modifiers) => InputAction::ToggleMark,
        Key::Character(character) => character_action(event, character),
        _ => InputAction::Ignore,
    }
}

fn character_action(event: KeyEvent, character: char) -> InputAction {
    if blocks_text(&event.modifiers) {
        return InputAction::Ignore;
    }
    if let Some(text) = event.text {
        if text.chars().any(|character| !character.is_control()) {
            return InputAction::Text(text);
        }
        return InputAction::Ignore;
    }
    if character.is_control() {
        return InputAction::Ignore;
    }
    InputAction::Text(character.to_string())
}

fn has_control_shortcut(event: &KeyEvent) -> bool {
    has(&event.modifiers, KeyModifier::Control) && !blocks_alt(&event.modifiers)
}

fn blocks_text(modifiers: &[KeyModifier]) -> bool {
    modifiers.iter().any(|modifier| {
        matches!(
            modifier,
            KeyModifier::Control
                | KeyModifier::Alt
                | KeyModifier::Super
                | KeyModifier::Hyper
                | KeyModifier::Meta
        )
    })
}

fn blocks_alt(modifiers: &[KeyModifier]) -> bool {
    modifiers.iter().any(|modifier| {
        matches!(
            modifier,
            KeyModifier::Alt | KeyModifier::Super | KeyModifier::Hyper | KeyModifier::Meta
        )
    })
}

fn has(modifiers: &[KeyModifier], wanted: KeyModifier) -> bool {
    modifiers.contains(&wanted)
}

#[cfg(test)]
mod tests {
    use kawi_plugin_sdk::ui_overlay::{Key, KeyEvent, KeyModifier};

    use super::{action_for, InputAction};
    use crate::session::state::MoveDirection;

    fn event(key: Key, modifiers: &[KeyModifier], text: Option<&str>) -> KeyEvent {
        KeyEvent {
            key,
            modifiers: modifiers.to_vec(),
            text: text.map(str::to_string),
        }
    }

    fn character(value: char, modifiers: &[KeyModifier], text: Option<&str>) -> KeyEvent {
        event(Key::Character(value), modifiers, text)
    }

    #[test]
    fn plain_characters_enter_query_text() {
        assert_eq!(
            action_for(character('a', &[], None)),
            InputAction::Text("a".to_string())
        );
        assert_eq!(
            action_for(character('a', &[KeyModifier::Shift], None)),
            InputAction::Text("a".to_string())
        );
    }

    #[test]
    fn key_text_takes_priority_over_the_symbol() {
        assert_eq!(
            action_for(character('q', &[], Some("\u{e9}"))),
            InputAction::Text("\u{e9}".to_string())
        );
        assert_eq!(
            action_for(character('q', &[], Some("\u{1b}"))),
            InputAction::Ignore
        );
    }

    #[test]
    fn text_blocking_modifiers_ignore_characters() {
        for modifier in [
            KeyModifier::Control,
            KeyModifier::Alt,
            KeyModifier::Super,
            KeyModifier::Hyper,
            KeyModifier::Meta,
        ] {
            assert_eq!(
                action_for(character('x', &[modifier], Some("x"))),
                InputAction::Ignore
            );
        }
    }

    #[test]
    fn control_shortcuts_map_to_navigation_and_close() {
        assert_eq!(
            action_for(character('p', &[KeyModifier::Control], None)),
            InputAction::Move(MoveDirection::Up)
        );
        assert_eq!(
            action_for(character('n', &[KeyModifier::Control], None)),
            InputAction::Move(MoveDirection::Down)
        );
        assert_eq!(
            action_for(character('u', &[KeyModifier::Control], None)),
            InputAction::ClearQuery
        );
        assert_eq!(
            action_for(character('r', &[KeyModifier::Control], None)),
            InputAction::Replace
        );
        assert_eq!(
            action_for(character('a', &[KeyModifier::Control], None)),
            InputAction::ReplaceAll
        );
        assert_eq!(
            action_for(character('c', &[KeyModifier::Control], None)),
            InputAction::Close
        );
        assert_eq!(
            action_for(character(
                'P',
                &[KeyModifier::Control, KeyModifier::Shift],
                None
            )),
            InputAction::Move(MoveDirection::Up)
        );
        assert_eq!(
            action_for(character(
                'p',
                &[KeyModifier::Control, KeyModifier::Alt],
                None
            )),
            InputAction::Ignore
        );
    }

    #[test]
    fn navigation_edit_and_accept_keys_map_cleanly() {
        assert_eq!(
            action_for(event(Key::Enter, &[], None)),
            InputAction::Accept
        );
        assert_eq!(
            action_for(event(Key::Enter, &[KeyModifier::Control], None)),
            InputAction::Ignore
        );
        assert_eq!(
            action_for(event(Key::Escape, &[], None)),
            InputAction::Close
        );
        assert_eq!(
            action_for(event(Key::Backspace, &[], None)),
            InputAction::Backspace
        );
        assert_eq!(
            action_for(event(Key::Up, &[], None)),
            InputAction::Move(MoveDirection::Up)
        );
        assert_eq!(
            action_for(event(Key::PageDown, &[], None)),
            InputAction::Move(MoveDirection::PageDown)
        );
        assert_eq!(
            action_for(event(Key::Tab, &[], None)),
            InputAction::ToggleMark
        );
        assert_eq!(
            action_for(event(Key::Tab, &[KeyModifier::Control], None)),
            InputAction::Ignore
        );
    }
}
