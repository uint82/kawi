use anyhow::Result;
use crossterm::event::KeyEvent;

use super::{FallbackStep, InjectionSource, StepAction, SyntheticAdvance, SyntheticStep};
use crate::app::{App, DiagnosticSource};
use crate::keymap::{KeyChord, Keymap};

impl App {
    pub(in crate::app) fn advance_synthetic_input(&mut self) -> Result<SyntheticAdvance> {
        let mut progressed = false;
        loop {
            if !self.synthetic.is_active() {
                break;
            }
            if self.plugin_ui.has_foreground() {
                self.handoff_synthetic_input();
                progressed = true;
                break;
            }
            if self.synthetic.is_waiting() {
                break;
            }
            let Some(step) = self.synthetic.next_step() else {
                let source = self.synthetic.pop_frame().flatten();
                if let Some(source) = source {
                    self.release_synthetic_source(source);
                }
                progressed = true;
                if source.is_some() && !self.synthetic.is_active() {
                    self.reset_synthetic_mapping_state();
                }
                continue;
            };
            progressed = true;
            self.synthetic.begin_dispatch(step.source);
            let result = self.dispatch_synthetic_step(step);
            self.synthetic.end_dispatch();
            match result {
                Ok(true) => {
                    self.stop_synthetic_input();
                    return Ok(SyntheticAdvance {
                        progressed,
                        quit: true,
                    });
                }
                Err(error) => {
                    self.stop_synthetic_input();
                    return Err(error);
                }
                Ok(false) => {}
            }
            if !self.synthetic.is_active() {
                break;
            }
        }
        Ok(SyntheticAdvance {
            progressed,
            quit: false,
        })
    }

    fn dispatch_synthetic_step(&mut self, step: SyntheticStep) -> Result<bool> {
        let previous_depth = self.synthetic_input_depth;
        if step.source.is_some() {
            self.synthetic_input_depth += 1;
        }
        let result = match step.action {
            StepAction::MacroKey(key) => self.process_replayed_key(key),
            StepAction::SendKey(key) => self.handle_key_inner(key),
            StepAction::FallbackRaw(chord) => {
                let action = self.keymap.map(chord.to_event(), self.editor.mode());
                self.dispatch_action(action)
            }
            StepAction::FallbackInput(key) => self.handle_keymap_input(key),
        };
        self.synthetic_input_depth = previous_depth;
        result
    }

    pub(in crate::app) fn schedule_fallback(
        &mut self,
        keys: Vec<KeyChord>,
        retry: Option<KeyEvent>,
    ) {
        let source = self.synthetic.current_source();
        let steps = keys
            .into_iter()
            .map(FallbackStep::Raw)
            .chain(retry.map(FallbackStep::Input))
            .collect();
        self.synthetic.push_fallback(steps, source);
    }

    pub(in crate::app) fn stop_synthetic_input(&mut self) {
        let Some(sources) = self.synthetic.clear() else {
            return;
        };
        for source in sources {
            self.release_synthetic_source(source);
        }
        self.reset_synthetic_mapping_state();
    }

    pub(in crate::app) fn handoff_synthetic_input(&mut self) {
        let source = self.synthetic.top_source();
        self.stop_synthetic_input();
        self.synthetic.discard_buffered_input();
        if let Some(source) = source {
            self.show_source_failure(
                DiagnosticSource::Plugin,
                source.ui_handoff_message().to_string(),
            );
        }
    }

    fn release_synthetic_source(&mut self, source: InjectionSource) {
        match source {
            InjectionSource::Macro => self.macros.leave_replay(),
            InjectionSource::SendKeys => {
                self.send_keys_depth = self.send_keys_depth.saturating_sub(1);
            }
        }
    }

    pub(in crate::app) fn reset_synthetic_mapping_state(&mut self) {
        self.keymaps.clear_pending();
        self.keymap.reset_pending();
        self.window_prefix = false;
    }

    pub(in crate::app) fn fail_current_synthetic_dispatch(&mut self) -> bool {
        if !self.synthetic.is_collecting() {
            return false;
        }
        self.stop_synthetic_input();
        true
    }

    pub(in crate::app) fn drain_plugin_ticket_failures(&mut self) -> bool {
        let failures = self.plugins.take_ticket_failures();
        let mut redraw = false;
        for failure in failures {
            if !self.synthetic.fail_tickets(&failure.tickets) {
                continue;
            }
            self.show_source_failure(
                DiagnosticSource::Plugin,
                format!(
                    "{}: {} dropped ({})",
                    kawi_plugin::sanitize(&failure.plugin),
                    kawi_plugin::sanitize(&failure.command),
                    failure.reason.label(),
                ),
            );
            self.stop_synthetic_input();
            redraw = true;
        }
        redraw
    }
}
