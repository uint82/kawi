use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use kawi_editor::BufferInfo;
use kawi_plugin::{
    ActivationEvent, BufferClosedEvent, BufferOpenedEvent, DiagnosticsChangedEvent,
    FileOpenedEvent, LanguageChangedEvent, ModeChangedEvent, NotifyOutcome,
};
use serde_json::Value;

use super::runtime::DeliveredDiagnostics;
use super::PluginRuntime;

mod state;
use crate::app::path_match::glob_matches;
use crate::keymap::KeyContext;

const MAX_ACTIVATION_EVENTS: usize = 256;

impl PluginRuntime {
    pub(super) fn sync_plugin_state(
        &mut self,
        editor: &mut kawi_editor::Editor,
        problems: &mut crate::app::problems::Problems,
        windows: &super::super::window::Windows,
        focus: Option<(u64, u64)>,
    ) {
        let closed = self.sync_open_buffers(editor);
        for path in closed {
            problems.clear_plugin_paths(&path);
        }
        self.sync_editor_events(editor, windows, focus);
        self.sync_mode(editor);
        self.sync_diagnostics(editor, problems);
        let changes = editor.take_buffer_changes();
        self.publish_buffer_changes(changes);
        self.flush_pending(Instant::now());
    }

    fn sync_diagnostics(
        &mut self,
        editor: &kawi_editor::Editor,
        problems: &crate::app::problems::Problems,
    ) {
        let revision = problems.revision();
        if self.last_diagnostics_revision == revision {
            return;
        }
        self.last_diagnostics_revision = revision;
        self.publish_changed_diagnostics(editor, problems, revision);
    }

    fn publish_changed_diagnostics(
        &mut self,
        editor: &kawi_editor::Editor,
        problems: &crate::app::problems::Problems,
        revision: u64,
    ) {
        let mut open = BTreeSet::new();
        for info in editor.buffer_infos() {
            let number = info.number as u64;
            open.insert(number);
            let Some(diagnostics) = self.changed_diagnostics(editor, problems, &info) else {
                continue;
            };
            self.notify_event(
                "diagnostics_changed",
                serde_json::to_value(DiagnosticsChangedEvent {
                    buffer: Some(number),
                    path: diagnostics.path.clone(),
                    revision,
                    diagnostics: diagnostics.summaries.clone(),
                })
                .unwrap_or(Value::Null),
            );
            self.delivered_diagnostics.insert(number, diagnostics);
        }
        self.delivered_diagnostics
            .retain(|number, _| open.contains(number));
    }

    fn changed_diagnostics(
        &mut self,
        editor: &kawi_editor::Editor,
        problems: &crate::app::problems::Problems,
        info: &BufferInfo,
    ) -> Option<DeliveredDiagnostics> {
        let number = info.number as u64;
        let Some(path) = info.path.as_deref() else {
            self.delivered_diagnostics.remove(&number);
            return None;
        };
        let snapshot = editor.buffer_snapshot(info.number)?;
        let entries = problems.problems_for_path(Path::new(path));
        let summaries = super::diagnostics::summaries(&entries, &snapshot);
        let previous = self.delivered_diagnostics.get(&number);
        if previous.is_some_and(|previous| previous.path == path && previous.summaries == summaries)
        {
            return None;
        }
        let should_publish = !summaries.is_empty() || previous.is_some();
        let current = DeliveredDiagnostics {
            path: path.to_string(),
            summaries,
        };
        if should_publish {
            return Some(current);
        }
        self.delivered_diagnostics.insert(number, current);
        None
    }

    pub(crate) fn emit_user_event(&mut self, name: String, payload: Option<String>) {
        let payload =
            serde_json::to_value(kawi_plugin::UserEvent { name, payload }).unwrap_or(Value::Null);
        self.notify_autocmd_event("user", payload);
    }

    pub(crate) fn file_saved(&mut self, buffer: usize, path: Option<String>, revision: u64) {
        self.notify_event(
            "file_saved",
            serde_json::to_value(kawi_plugin::FileSavedEvent {
                buffer: buffer as u64,
                path,
                revision,
            })
            .unwrap_or(Value::Null),
        );
    }

    fn sync_open_buffers(&mut self, editor: &kawi_editor::Editor) -> Vec<std::path::PathBuf> {
        let infos = editor.buffer_infos();
        let mut current = BTreeMap::new();
        for info in infos {
            let number = info.number as u64;
            match self.known_buffers.get(&number) {
                None => self.publish_buffer_opened(&info),
                Some(previous) if previous.language != info.language => {
                    self.notify_autocmd_event(
                        "language_changed",
                        serde_json::to_value(LanguageChangedEvent {
                            buffer: number,
                            path: info.path.clone(),
                            previous: previous.language.clone(),
                            language: info.language.clone(),
                        })
                        .unwrap_or(Value::Null),
                    );
                }
                Some(_) => {}
            }
            current.insert(number, info);
        }
        self.buffer_variables
            .retain(|number, _| current.contains_key(number));
        let closed = self
            .known_buffers
            .iter()
            .filter(|(number, _)| !current.contains_key(number))
            .map(|(number, info)| (*number, info.path.clone()))
            .collect::<Vec<_>>();
        let mut closed_paths = Vec::new();
        for (number, path) in closed {
            if let Some(path) = path.as_deref() {
                closed_paths.push(std::path::PathBuf::from(path));
            }
            self.notify_event(
                "buffer_closed",
                serde_json::to_value(BufferClosedEvent {
                    buffer: number,
                    path,
                })
                .unwrap_or(Value::Null),
            );
        }
        self.known_buffers = current;
        closed_paths
    }

    fn publish_buffer_opened(&mut self, info: &BufferInfo) {
        let number = info.number as u64;
        let opened = serde_json::to_value(BufferOpenedEvent {
            buffer: number,
            path: info.path.clone(),
            language: info.language.clone(),
            revision: info.revision,
        })
        .unwrap_or(Value::Null);
        self.notify_event("buffer_opened", opened.clone());
        let Some(path) = info.path.as_deref() else {
            return;
        };
        let file_opened = serde_json::to_value(FileOpenedEvent {
            buffer: number,
            path: path.to_string(),
            language: info.language.clone(),
            revision: info.revision,
        })
        .unwrap_or(Value::Null);
        self.notify_event("file_opened", file_opened.clone());
        self.activate_file_open(
            path,
            info.language.as_deref(),
            &[("buffer_opened", opened), ("file_opened", file_opened)],
        );
    }

    fn activate_file_open(&mut self, path: &str, language: Option<&str>, events: &[(&str, Value)]) {
        let Some(host) = self.host.as_ref() else {
            return;
        };
        let active = self
            .catalog
            .plugins
            .iter()
            .filter(|plugin| {
                plugin
                    .manifest
                    .activation_events
                    .iter()
                    .any(|event| activation_matches(event, path, language))
            })
            .map(|plugin| {
                (
                    plugin.manifest.name.clone(),
                    plugin.manifest.subscribes.clone(),
                )
            })
            .collect::<Vec<_>>();
        for (name, subscribes) in active {
            if self.status(&name) == Some(kawi_plugin::PluginStatus::Ready) {
                continue;
            }
            let _ = host.activate(&name);
            let pending = self.pending_activation_events.entry(name).or_default();
            for (event, payload) in events {
                if !subscribes.iter().any(|subscribed| subscribed == event) {
                    continue;
                }
                if pending.len() >= MAX_ACTIVATION_EVENTS {
                    pending.pop_front();
                }
                pending.push_back(((*event).to_string(), payload.clone()));
            }
        }
    }

    pub(super) fn flush_activation_events(&mut self) {
        let ready = self
            .pending_activation_events
            .keys()
            .filter(|name| self.status(name) == Some(kawi_plugin::PluginStatus::Ready))
            .cloned()
            .collect::<Vec<_>>();
        for name in ready {
            let Some(events) = self.pending_activation_events.remove(&name) else {
                continue;
            };
            for (event, payload) in events {
                if self.send(&name, &event, payload) == Some(NotifyOutcome::Overflow) {
                    self.push_log(&name, "event queue full; dropping activation event");
                }
            }
        }
    }

    fn sync_mode(&mut self, editor: &kawi_editor::Editor) {
        let Some(context) = KeyContext::from_mode(editor.mode()) else {
            return;
        };
        let current = (editor.buffer_number() as u64, context.name().to_string());
        let previous = self.last_mode.replace(current.clone());
        let Some((buffer, from)) = previous else {
            return;
        };
        if buffer == current.0 && from == current.1 {
            return;
        }
        self.notify_event(
            "mode_changed",
            serde_json::to_value(ModeChangedEvent {
                buffer: current.0,
                from,
                to: current.1,
            })
            .unwrap_or(Value::Null),
        );
    }

    fn notify_autocmd_event(&mut self, event: &str, payload: Value) {
        #[cfg(test)]
        self.test_events.push((event.to_string(), payload.clone()));
        self.dispatch_autocmd_callbacks(event, &payload);
    }

    fn notify_event(&mut self, event: &str, payload: Value) {
        #[cfg(test)]
        self.test_events.push((event.to_string(), payload.clone()));
        let mut overflowed = Vec::new();
        for plugin in &self.catalog.plugins {
            if self.send(&plugin.manifest.name, event, payload.clone())
                == Some(NotifyOutcome::Overflow)
            {
                overflowed.push(plugin.manifest.name.clone());
            }
        }
        for plugin in overflowed {
            self.push_log(&plugin, "event queue full; dropping event");
        }
        self.dispatch_autocmd_callbacks(event, &payload);
    }

    pub(super) fn dispatch_autocmd_callbacks(&mut self, event: &str, payload: &Value) {
        let fires = self.dispatch_autocmds(event, payload);
        if fires.is_empty() {
            return;
        }
        let Some(host) = self.host.as_ref() else {
            return;
        };
        let mut overflowed = Vec::new();
        for fire in fires {
            if host
                .callback(&fire.plugin, fire.id, event, payload.clone())
                .is_ok_and(|outcome| outcome == NotifyOutcome::Overflow)
            {
                overflowed.push(fire.plugin);
            }
        }
        for plugin in overflowed {
            self.push_log(&plugin, "callback queue full; dropping autocmd callback");
        }
    }

    pub(super) fn send(&self, plugin: &str, event: &str, payload: Value) -> Option<NotifyOutcome> {
        self.host.as_ref()?.notify(plugin, event, payload).ok()
    }
}

fn activation_matches(event: &ActivationEvent, path: &str, language: Option<&str>) -> bool {
    if event.event != "on_file_open" {
        return false;
    }
    let filetype_matches = event.filetypes.is_empty()
        || language.is_some_and(|language| {
            event
                .filetypes
                .iter()
                .any(|filetype| filetype.eq_ignore_ascii_case(language))
        });
    let glob_matches =
        event.globs.is_empty() || event.globs.iter().any(|glob| matches_path(glob, path));
    filetype_matches && glob_matches
}

fn matches_path(pattern: &str, path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    glob_matches(pattern, path) || glob_matches(pattern, name)
}
