use std::collections::{BTreeSet, VecDeque};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use super::plugin::TicketId;
use crate::keymap::KeyChord;

mod runner;

const MACRO_UI_HANDOFF: &str = "Macro stopped: plugin UI opened";
const SEND_KEYS_UI_HANDOFF: &str = "keys.send stopped: plugin UI opened";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InjectionSource {
    Macro,
    SendKeys,
}

impl InjectionSource {
    pub(super) fn ui_handoff_message(self) -> &'static str {
        match self {
            Self::Macro => MACRO_UI_HANDOFF,
            Self::SendKeys => SEND_KEYS_UI_HANDOFF,
        }
    }
}

pub(super) enum StepAction {
    MacroKey(KeyEvent),
    SendKey(KeyEvent),
    FallbackRaw(KeyChord),
    FallbackInput(KeyEvent),
}

pub(super) struct SyntheticStep {
    pub(super) action: StepAction,
    pub(super) source: Option<InjectionSource>,
}

#[derive(Debug, Clone)]
pub(super) enum FallbackStep {
    Raw(KeyChord),
    Input(KeyEvent),
}

struct KeyFrame {
    keys: Vec<KeyEvent>,
    position: usize,
    rounds_left: usize,
    source: InjectionSource,
}

impl KeyFrame {
    fn next_key(&mut self) -> Option<KeyEvent> {
        if self.keys.is_empty() {
            return None;
        }
        if self.position < self.keys.len() {
            let key = self.keys[self.position];
            self.position += 1;
            return Some(key);
        }
        if self.rounds_left <= 1 {
            return None;
        }
        self.rounds_left -= 1;
        self.position = 1;
        self.keys.first().copied()
    }
}

struct FallbackFrame {
    steps: Vec<FallbackStep>,
    position: usize,
    source: Option<InjectionSource>,
}

impl FallbackFrame {
    fn next_step(&mut self) -> Option<FallbackStep> {
        let step = self.steps.get(self.position)?.clone();
        self.position += 1;
        Some(step)
    }
}

enum Frame {
    Keys(KeyFrame),
    Fallback(FallbackFrame),
}

#[derive(Default)]
pub(super) struct SyntheticInput {
    frames: Vec<Frame>,
    pending: BTreeSet<TicketId>,
    collecting: bool,
    current_source: Option<InjectionSource>,
    next_ticket: TicketId,
    buffered: VecDeque<Event>,
}

impl SyntheticInput {
    pub(super) fn is_active(&self) -> bool {
        !self.frames.is_empty()
    }

    pub(super) fn is_collecting(&self) -> bool {
        self.collecting
    }

    pub(super) fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(super) fn can_advance(&self) -> bool {
        self.is_active() && !self.is_waiting()
    }

    pub(super) fn current_source(&self) -> Option<InjectionSource> {
        self.current_source
    }

    pub(super) fn top_source(&self) -> Option<InjectionSource> {
        self.frames.last().and_then(|frame| match frame {
            Frame::Keys(frame) => Some(frame.source),
            Frame::Fallback(frame) => frame.source,
        })
    }

    pub(super) fn push_macro(&mut self, keys: Vec<KeyEvent>, count: usize) {
        if keys.is_empty() || count == 0 {
            return;
        }
        self.frames.push(Frame::Keys(KeyFrame {
            keys,
            position: 0,
            rounds_left: count,
            source: InjectionSource::Macro,
        }));
    }

    pub(super) fn push_send_keys(&mut self, keys: Vec<KeyEvent>) {
        if keys.is_empty() {
            return;
        }
        self.frames.push(Frame::Keys(KeyFrame {
            keys,
            position: 0,
            rounds_left: 1,
            source: InjectionSource::SendKeys,
        }));
    }

    pub(super) fn push_fallback(
        &mut self,
        steps: Vec<FallbackStep>,
        source: Option<InjectionSource>,
    ) {
        if steps.is_empty() {
            return;
        }
        self.frames.push(Frame::Fallback(FallbackFrame {
            steps,
            position: 0,
            source,
        }));
    }

    pub(super) fn next_step(&mut self) -> Option<SyntheticStep> {
        let frame = self.frames.last_mut()?;
        match frame {
            Frame::Keys(frame) => frame.next_key().map(|key| SyntheticStep {
                action: match frame.source {
                    InjectionSource::Macro => StepAction::MacroKey(key),
                    InjectionSource::SendKeys => StepAction::SendKey(key),
                },
                source: Some(frame.source),
            }),
            Frame::Fallback(frame) => {
                let source = frame.source;
                frame.next_step().map(|step| SyntheticStep {
                    action: match step {
                        FallbackStep::Raw(chord) => StepAction::FallbackRaw(chord),
                        FallbackStep::Input(key) => StepAction::FallbackInput(key),
                    },
                    source,
                })
            }
        }
    }

    pub(super) fn pop_frame(&mut self) -> Option<Option<InjectionSource>> {
        match self.frames.pop()? {
            Frame::Keys(frame) => Some(Some(frame.source)),
            Frame::Fallback(frame) => Some(frame.source),
        }
    }

    pub(super) fn clear(&mut self) -> Option<Vec<InjectionSource>> {
        let was_active = !self.frames.is_empty();
        let sources = self
            .frames
            .drain(..)
            .filter_map(|frame| match frame {
                Frame::Keys(frame) => Some(frame.source),
                Frame::Fallback(_) => None,
            })
            .collect();
        self.pending.clear();
        self.collecting = false;
        self.current_source = None;
        was_active.then_some(sources)
    }

    pub(super) fn begin_dispatch(&mut self, source: Option<InjectionSource>) {
        self.collecting = source.is_some();
        self.current_source = source;
    }

    pub(super) fn end_dispatch(&mut self) {
        self.collecting = false;
        self.current_source = None;
    }

    pub(super) fn reserve_ticket(&mut self) -> Option<TicketId> {
        if !self.collecting {
            return None;
        }
        let ticket = self.next_ticket;
        self.next_ticket = self.next_ticket.wrapping_add(1);
        Some(ticket)
    }

    pub(super) fn accept_ticket(&mut self, ticket: TicketId) {
        if self.collecting {
            self.pending.insert(ticket);
        }
    }

    pub(super) fn resolve_tickets(&mut self, tickets: &[TicketId]) {
        for ticket in tickets {
            self.pending.remove(ticket);
        }
    }

    pub(super) fn fail_tickets(&mut self, tickets: &[TicketId]) -> bool {
        let mut failed = false;
        for ticket in tickets {
            failed |= self.pending.remove(ticket);
        }
        failed
    }

    pub(super) fn buffer_event(&mut self, event: Event) {
        self.buffered.push_back(event);
    }

    pub(super) fn take_buffered_event(&mut self) -> Option<Event> {
        self.buffered.pop_front()
    }

    pub(super) fn discard_buffered_input(&mut self) {
        self.buffered.clear();
    }
}

pub(super) fn is_interrupt_key(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub(super) struct SyntheticAdvance {
    pub(super) progressed: bool,
    pub(super) quit: bool,
}
