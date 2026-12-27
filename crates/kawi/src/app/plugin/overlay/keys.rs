use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kawi_plugin::{Key, KeyModifier, OverlayCloseReason, OverlayEvent, OverlayKeyEvent};

use super::state::OverlayEffect;
use crate::app::App;

impl App {
    pub(crate) fn handle_plugin_overlay_key(
        &mut self,
        id: u64,
        key: KeyEvent,
    ) -> anyhow::Result<bool> {
        if overlay_closes_on_key(&key) {
            self.close_plugin_overlay_id(id, OverlayCloseReason::Escape);
            return Ok(false);
        }
        let event = OverlayEvent::Key(overlay_key_event(key));
        self.emit_plugin_overlay_to(id, event);
        Ok(false)
    }

    pub(crate) fn key_waits_for_overlay(&self, key: &KeyEvent) -> bool {
        if self.synthetic_input_depth != 0
            || self.has_native_dialog_active()
            || !self.plugin_ui.has_foreground()
            || self.plugin_ui.focused_overlay().is_none()
        {
            return false;
        }
        !overlay_closes_on_key(key) && !overlay_command_key(key)
    }

    pub(crate) fn close_plugin_overlay(&mut self, reason: OverlayCloseReason) -> bool {
        let Some((_, id)) = self.plugin_ui.focused_overlay() else {
            return false;
        };
        self.close_plugin_overlay_id(id, reason)
    }

    pub(crate) fn close_plugin_overlay_id(&mut self, id: u64, reason: OverlayCloseReason) -> bool {
        let Some((_, focused)) = self.plugin_ui.focused_overlay() else {
            return false;
        };
        if focused != id {
            return false;
        }
        let effect = self.plugin_overlays.close_active(id, reason);
        self.plugin_ui.remove_overlay_focus(id);
        self.finish_overlay_effect(effect);
        true
    }

    pub(crate) fn emit_plugin_overlay_to(&mut self, id: u64, event: OverlayEvent) {
        let effect = self.plugin_overlays.emit(id, event);
        self.finish_overlay_effect(effect);
    }

    pub(crate) fn finish_overlay_effect(&mut self, effect: OverlayEffect) {
        for id in effect.released {
            self.plugin_ui.release_handle(id);
        }
        if let Some((waiter, event)) = effect.response {
            self.respond_plugin_overlay(waiter, event);
        }
    }

    pub(crate) fn respond_plugin_overlay(
        &mut self,
        waiter: super::state::OverlayWaiter,
        event: OverlayEvent,
    ) {
        let value = serde_json::to_value(event).unwrap_or(serde_json::Value::Null);
        let _ = self
            .plugins
            .respond(&waiter.plugin, waiter.request, Ok(value));
    }

    pub(crate) fn paste_plugin_overlay(&mut self, text: &str) -> bool {
        let Some((_, id)) = self.plugin_ui.focused_overlay() else {
            return false;
        };
        self.emit_plugin_overlay_to(id, OverlayEvent::Paste(text.to_string()));
        true
    }
}

pub(crate) fn overlay_closes_on_key(key: &KeyEvent) -> bool {
    key.code == KeyCode::Esc
        || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
}

pub(crate) fn overlay_command_key(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char(':')
}

fn overlay_key_event(key: KeyEvent) -> OverlayKeyEvent {
    let text = match key.code {
        KeyCode::Char(value) => Some(value.to_string()),
        _ => None,
    };
    OverlayKeyEvent {
        key: key_code(key.code),
        modifiers: key_modifiers(key.modifiers),
        text,
    }
}

fn key_code(code: KeyCode) -> Key {
    match code {
        KeyCode::Char(value) => Key::Character(value),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Escape,
        KeyCode::Tab => Key::Tab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Insert => Key::Insert,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::F(value) => Key::Function(value),
        other => Key::Other(format!("{other:?}")),
    }
}

fn key_modifiers(modifiers: KeyModifiers) -> Vec<KeyModifier> {
    let mut result = Vec::new();
    if modifiers.contains(KeyModifiers::SHIFT) {
        result.push(KeyModifier::Shift);
    }
    if modifiers.contains(KeyModifiers::CONTROL) {
        result.push(KeyModifier::Control);
    }
    if modifiers.contains(KeyModifiers::ALT) {
        result.push(KeyModifier::Alt);
    }
    if modifiers.contains(KeyModifiers::SUPER) {
        result.push(KeyModifier::Super);
    }
    if modifiers.contains(KeyModifiers::HYPER) {
        result.push(KeyModifier::Hyper);
    }
    if modifiers.contains(KeyModifiers::META) {
        result.push(KeyModifier::Meta);
    }
    result
}
