use std::collections::VecDeque;

use crossterm::event::KeyEvent;
use kawi_picker::Picker;
use kawi_plugin::{
    PickerParams, RpcError, UiConfirmParams, UiInputParams, UiProgressFinishParams,
    UiProgressStartParams, UiProgressUpdateParams, UiPromptOutcome, UiSelectParams,
};
use kawi_tui::frame::PromptMenu;
use serde_json::Value;

mod handles;
mod host;
mod progress;
mod prompt;
mod validation;

use handles::{kind_not_found, limit_error, UiHandleKind, UiHandles, MAX_UI_FOCUS};
use progress::ProgressSession;
use prompt::PromptSession;

#[derive(Default)]
pub(crate) struct PluginUi {
    handles: UiHandles,
    prompts: Vec<(u64, PromptSession)>,
    progress: Vec<ProgressSession>,
    focus: VecDeque<FocusEntry>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiFocus {
    Prompt(u64),
    Overlay(u64),
}

struct FocusEntry {
    plugin: String,
    target: UiFocus,
}

pub(crate) struct PromptCompletion {
    pub(crate) plugin: String,
    pub(crate) request: Value,
    pub(crate) outcome: UiPromptOutcome,
}

impl PluginUi {
    pub(crate) fn open_input(
        &mut self,
        plugin: &str,
        request: Value,
        params: UiInputParams,
    ) -> Result<(), RpcError> {
        let session = PromptSession::input(plugin, request, params)?;
        self.queue_prompt(plugin, session)
    }

    pub(crate) fn open_select(
        &mut self,
        plugin: &str,
        request: Value,
        params: UiSelectParams,
    ) -> Result<(), RpcError> {
        let session = PromptSession::select(plugin, request, params)?;
        self.queue_prompt(plugin, session)
    }

    pub(crate) fn open_picker(
        &mut self,
        plugin: &str,
        request: Value,
        params: PickerParams,
    ) -> Result<(), RpcError> {
        let session = PromptSession::new_picker(plugin, request, params)?;
        self.queue_prompt(plugin, session)
    }

    pub(crate) fn open_confirm(
        &mut self,
        plugin: &str,
        request: Value,
        params: UiConfirmParams,
    ) -> Result<(), RpcError> {
        let session = PromptSession::confirm(plugin, request, params)?;
        self.queue_prompt(plugin, session)
    }

    pub(crate) fn start_progress(
        &mut self,
        plugin: &str,
        params: UiProgressStartParams,
    ) -> Result<u64, RpcError> {
        let session = ProgressSession::start(plugin, params)?;
        let id = self.handles.allocate(plugin, UiHandleKind::Progress)?;
        self.progress.push(session.with_id(id));
        Ok(id)
    }

    #[cfg(test)]
    pub(crate) fn update_progress(
        &mut self,
        params: UiProgressUpdateParams,
    ) -> Result<bool, RpcError> {
        let id = params.id;
        self.progress_mut(id)?.update(params)
    }

    pub(crate) fn update_progress_for(
        &mut self,
        plugin: &str,
        params: UiProgressUpdateParams,
    ) -> Result<bool, RpcError> {
        self.handles
            .validate(plugin, params.id, UiHandleKind::Progress)?;
        let id = params.id;
        self.owned_progress_mut(plugin, id)?.update(params)
    }

    #[cfg(test)]
    pub(crate) fn finish_progress(
        &mut self,
        params: UiProgressFinishParams,
    ) -> Result<(), RpcError> {
        let id = params.id;
        self.progress_mut(id)?.finish(id)?;
        self.progress.retain(|progress| progress.id() != id);
        self.handles.release(id);
        Ok(())
    }

    pub(crate) fn finish_progress_for(
        &mut self,
        plugin: &str,
        params: UiProgressFinishParams,
    ) -> Result<(), RpcError> {
        self.handles
            .validate(plugin, params.id, UiHandleKind::Progress)?;
        self.owned_progress_mut(plugin, params.id)?
            .finish(params.id)?;
        self.progress
            .retain(|progress| !(progress.plugin() == plugin && progress.id() == params.id));
        self.handles.release(params.id);
        Ok(())
    }

    pub(crate) fn cancel_progress(&mut self) -> Option<(String, u64)> {
        let progress = self
            .progress
            .iter_mut()
            .rev()
            .find(|progress| !progress.is_canceled())?;
        progress.cancel();
        Some((progress.plugin().to_string(), progress.id()))
    }

    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> Option<PromptCompletion> {
        let UiFocus::Prompt(id) = self.focus.front()?.target else {
            return None;
        };
        let index = self
            .prompts
            .iter()
            .position(|(prompt_id, _)| *prompt_id == id)?;
        let outcome = self.prompts[index].1.handle_key(key)?;
        let (_, session) = self.prompts.remove(index);
        self.focus.pop_front();
        self.handles.release(id);
        Some(PromptCompletion {
            plugin: session.plugin,
            request: session.request,
            outcome,
        })
    }

    pub(crate) fn paste(&mut self, text: &str) -> bool {
        let Some(FocusEntry {
            target: UiFocus::Prompt(id),
            ..
        }) = self.focus.front()
        else {
            return false;
        };
        let Some((_, session)) = self
            .prompts
            .iter_mut()
            .find(|(prompt_id, _)| prompt_id == id)
        else {
            return false;
        };
        session.paste(text);
        true
    }

    #[cfg(test)]
    pub(crate) fn has_prompt(&self) -> bool {
        !self.prompts.is_empty()
    }

    pub(crate) fn has_foreground(&self) -> bool {
        !self.focus.is_empty()
    }

    pub(crate) fn prompt(&self) -> Option<PromptMenu<'_>> {
        let UiFocus::Prompt(id) = self.focus.front()?.target else {
            return None;
        };
        self.prompts
            .iter()
            .find(|(prompt_id, _)| *prompt_id == id)?
            .1
            .menu()
    }

    pub(crate) fn picker(&self) -> Option<&Picker> {
        let UiFocus::Prompt(id) = self.focus.front()?.target else {
            return None;
        };
        self.prompts
            .iter()
            .find(|(prompt_id, _)| *prompt_id == id)?
            .1
            .picker()
    }

    pub(crate) fn progress_text(&self) -> Option<String> {
        let text = self
            .progress
            .iter()
            .filter_map(ProgressSession::text)
            .collect::<Vec<_>>()
            .join(" | ");
        (!text.is_empty()).then_some(text)
    }

    pub(crate) fn remove_plugin(&mut self, plugin: &str) -> Vec<(String, Value)> {
        let mut requests = Vec::new();
        self.prompts.retain(|(_, prompt)| {
            if prompt.plugin == plugin {
                requests.push((prompt.plugin.clone(), prompt.request.clone()));
                false
            } else {
                true
            }
        });
        self.progress.retain(|progress| progress.plugin() != plugin);
        self.focus.retain(|entry| entry.plugin != plugin);
        self.handles.release_plugin(plugin);
        requests
    }

    pub(crate) fn allocate_panel(&mut self, plugin: &str) -> Result<u64, RpcError> {
        self.handles.allocate(plugin, UiHandleKind::Panel)
    }

    pub(crate) fn allocate_overlay(
        &mut self,
        plugin: &str,
        takes_focus: bool,
    ) -> Result<u64, RpcError> {
        if takes_focus && self.focus.len() >= MAX_UI_FOCUS {
            return Err(limit_error("UI focus queue limit reached"));
        }
        self.handles.allocate(plugin, UiHandleKind::Overlay)
    }

    pub(crate) fn add_overlay_focus(&mut self, plugin: &str, id: u64) -> Result<(), RpcError> {
        self.validate_overlay(plugin, id)?;
        if self.has_overlay_focus(id) {
            return Ok(());
        }
        if self.focus.len() >= MAX_UI_FOCUS {
            return Err(limit_error("UI focus queue limit reached"));
        }
        self.focus.push_back(FocusEntry {
            plugin: plugin.to_string(),
            target: UiFocus::Overlay(id),
        });
        Ok(())
    }

    pub(crate) fn remove_overlay_focus(&mut self, id: u64) {
        self.focus
            .retain(|entry| entry.target != UiFocus::Overlay(id));
    }

    pub(crate) fn has_overlay_focus(&self, id: u64) -> bool {
        self.focus
            .iter()
            .any(|entry| entry.target == UiFocus::Overlay(id))
    }

    pub(crate) fn focused_overlay(&self) -> Option<(String, u64)> {
        match self.focus.front()? {
            FocusEntry {
                plugin,
                target: UiFocus::Overlay(id),
            } => Some((plugin.clone(), *id)),
            _ => None,
        }
    }

    pub(crate) fn validate_overlay(&self, plugin: &str, id: u64) -> Result<(), RpcError> {
        self.handles.validate(plugin, id, UiHandleKind::Overlay)
    }

    pub(crate) fn validate_panel(&self, plugin: &str, id: u64) -> Result<(), RpcError> {
        self.handles.validate(plugin, id, UiHandleKind::Panel)
    }

    pub(crate) fn release_handle(&mut self, id: u64) {
        self.handles.release(id);
    }

    fn queue_prompt(&mut self, plugin: &str, session: PromptSession) -> Result<(), RpcError> {
        if self.focus.len() >= MAX_UI_FOCUS {
            return Err(limit_error("UI focus queue limit reached"));
        }
        let id = self.handles.allocate(plugin, UiHandleKind::Prompt)?;
        self.prompts.push((id, session));
        self.focus.push_back(FocusEntry {
            plugin: plugin.to_string(),
            target: UiFocus::Prompt(id),
        });
        Ok(())
    }

    #[cfg(test)]
    fn progress_mut(&mut self, id: u64) -> Result<&mut ProgressSession, RpcError> {
        self.progress
            .iter_mut()
            .find(|progress| progress.id() == id)
            .ok_or_else(|| kind_not_found(UiHandleKind::Progress))
    }

    fn owned_progress_mut(
        &mut self,
        plugin: &str,
        id: u64,
    ) -> Result<&mut ProgressSession, RpcError> {
        self.progress
            .iter_mut()
            .find(|progress| progress.plugin() == plugin && progress.id() == id)
            .ok_or_else(|| kind_not_found(UiHandleKind::Progress))
    }
}

#[cfg(test)]
mod tests;

impl crate::app::App {
    pub(crate) fn handle_plugin_ui_key(&mut self, key: KeyEvent) {
        let Some(completion) = self.plugin_ui.handle_key(key) else {
            return;
        };
        let value = serde_json::to_value(completion.outcome).unwrap_or(Value::Null);
        let _ = self
            .plugins
            .respond(&completion.plugin, completion.request, Ok(value));
    }

    pub(crate) fn paste_plugin_ui(&mut self, text: &str) -> bool {
        self.plugin_ui.paste(text)
    }

    pub(crate) fn cancel_plugin_progress(&mut self) -> anyhow::Result<bool> {
        if self.plugin_ui.cancel_progress().is_none() {
            self.show_message("No plugin progress to cancel".to_string());
        } else {
            self.show_message("Canceled plugin progress".to_string());
        }
        Ok(false)
    }
}
