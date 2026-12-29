use std::time::{Duration, Instant};

use kawi_editor::Mode;
use kawi_tui::frame::KeyRow;

use super::overlay::keymenu::{
    chord_breadcrumb, merge_key_rows, plain_chord, plugin_hint_rows, static_guide_rows,
};
use super::App;
use crate::keymap::{KeyChord, KeyContext, Keymap};
use crate::vim::guide::{self, Guide};

pub(super) enum PendingLeader<'a> {
    BuiltIn(crate::leader::LeaderPath),
    Resolver(&'a [KeyChord]),
}

pub(super) struct KeyGuideCache {
    pub(super) prefix: String,
    pub(super) mode: Mode,
    pub(super) breadcrumb: String,
    pub(super) hint: Option<&'static str>,
    pub(super) rows: Vec<KeyRow>,
    resolver: bool,
    keymap_revision: u64,
}

struct PendingGuide {
    prefix: String,
    breadcrumb: String,
    resolver: bool,
    chords: Option<Vec<KeyChord>>,
}

impl PendingGuide {
    fn static_guide(&self, mode: Mode) -> Option<Guide> {
        match &self.chords {
            Some(chords) => {
                if !mode.is_normal_state() {
                    return None;
                }
                let prefix = plain_chords_prefix(chords)?;
                guide::guide(&prefix, mode)
            }
            None => guide::guide(&self.prefix, mode),
        }
    }
}

impl App {
    pub(super) fn sync_keyguide(&mut self) -> bool {
        let now = Instant::now();
        if !self.keyguide_enabled {
            return self.clear_keyguide();
        }
        if self.pending_leader().is_some() {
            self.keyguide_cache = None;
            return self.update_keyguide_visibility(now);
        }
        let mode = self.editor.mode();
        let Some(pending) = self.pending_keyguide(mode) else {
            return self.clear_keyguide();
        };
        let revision = self.keymaps.revision();
        let is_cached = self.keyguide_cache.as_ref().is_some_and(|cache| {
            cache.prefix == pending.prefix
                && cache.mode == mode
                && cache.resolver == pending.resolver
                && (!pending.resolver || cache.keymap_revision == revision)
        });
        if !is_cached {
            let guide = pending.static_guide(mode);
            let hints = pending
                .chords
                .as_deref()
                .map(|chords| plugin_hint_rows(self, mode, chords))
                .unwrap_or_default();
            let hint = guide.as_ref().and_then(|guide| guide.hint);
            let static_rows = guide.map(static_guide_rows).unwrap_or_default();
            let rows = merge_key_rows(static_rows, hints);
            if rows.is_empty() && hint.is_none() {
                return self.clear_keyguide();
            }
            self.keyguide_cache = Some(KeyGuideCache {
                prefix: pending.prefix,
                mode,
                breadcrumb: pending.breadcrumb,
                hint,
                rows,
                resolver: pending.resolver,
                keymap_revision: revision,
            });
        }
        self.update_keyguide_visibility(now)
    }

    pub(super) fn pending_leader(&self) -> Option<PendingLeader<'_>> {
        if let Some(path) = self.keymap.leader_path() {
            return Some(PendingLeader::BuiltIn(path));
        }
        self.resolver_leader_chords().map(PendingLeader::Resolver)
    }

    pub(super) fn leader_prefix_is_incomplete(&self) -> bool {
        let Some(PendingLeader::Resolver(chords)) = self.pending_leader() else {
            return false;
        };
        let Some(context) = KeyContext::from_mode(self.editor.mode()) else {
            return false;
        };
        self.keymaps.binding_at(context, chords).is_none()
    }

    fn resolver_leader_chords(&self) -> Option<&[KeyChord]> {
        let mode = self.editor.mode();
        if !mode.is_normal_state() {
            return None;
        }
        let context = KeyContext::from_mode(mode)?;
        if self.keymaps.pending_context() != Some(context) {
            return None;
        }
        let chords = self.keymaps.pending_chords();
        let (leader, _) = chords.split_first()?;
        self.leaders.contains(leader).then_some(chords)
    }

    fn pending_keyguide(&self, mode: Mode) -> Option<PendingGuide> {
        if let Some(prefix) = self.keymap.pending_keys() {
            return Some(PendingGuide {
                prefix: prefix.to_string(),
                breadcrumb: guide::guide_breadcrumb(prefix),
                resolver: false,
                chords: None,
            });
        }
        let context = KeyContext::from_mode(mode)?;
        if self.keymaps.pending_context() != Some(context) {
            return None;
        }
        let chords = self.keymaps.pending_chords();
        if chords.is_empty() {
            return None;
        }
        let prefix = self.keymaps.pending_text()?;
        Some(PendingGuide {
            prefix,
            breadcrumb: chord_breadcrumb(chords),
            resolver: true,
            chords: Some(chords.to_vec()),
        })
    }

    pub(super) fn keyguide_wait_timeout(&self) -> Option<Duration> {
        if !self.keyguide_enabled || self.keyguide_visible {
            return None;
        }
        let since = self.keyguide_since?;
        Some(self.keyguide_delay.saturating_sub(since.elapsed()))
    }

    fn update_keyguide_visibility(&mut self, now: Instant) -> bool {
        if self.keyguide_since.is_none() {
            self.keyguide_since = Some(now);
        }
        let since = self.keyguide_since.unwrap_or(now);
        let visible =
            self.keyguide_delay.is_zero() || now.duration_since(since) >= self.keyguide_delay;
        let changed = visible != self.keyguide_visible;
        self.keyguide_visible = visible;
        changed
    }

    fn clear_keyguide(&mut self) -> bool {
        let changed = self.keyguide_visible;
        self.keyguide_since = None;
        self.keyguide_visible = false;
        self.keyguide_cache = None;
        changed
    }
}

fn plain_chords_prefix(chords: &[KeyChord]) -> Option<String> {
    let mut prefix = String::new();
    for chord in chords {
        let character = plain_chord(*chord)?;
        if character.is_ascii_digit() {
            return None;
        }
        prefix.push(character);
    }
    (!prefix.is_empty()).then_some(prefix)
}
