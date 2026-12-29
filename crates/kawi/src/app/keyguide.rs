use std::time::{Duration, Instant};

use kawi_editor::Mode;
use kawi_tui::frame::KeyRow;

use super::overlay::keymenu::{chord_breadcrumb, merge_guide_rows, plain_chord, registry_rows};
use super::App;
use crate::keymap::{KeyChord, KeyContext, Keymap};
use crate::vim::guide::{self, Guide};

pub(super) struct KeyGuideCache {
    pub(super) prefix: String,
    pub(super) mode: Mode,
    pub(super) breadcrumb: String,
    pub(super) hint: Option<&'static str>,
    pub(super) rows: Vec<KeyRow>,
    keymap_revision: u64,
}

struct PendingGuide {
    prefix: String,
    breadcrumb: String,
    chords: Option<Vec<KeyChord>>,
    is_leader: bool,
}

impl PendingGuide {
    fn native_guide(&self, mode: Mode) -> Option<Guide> {
        if self.is_leader || !mode.is_normal_state() {
            return None;
        }
        match &self.chords {
            Some(chords) => {
                let prefix = plain_chords_prefix(chords)?;
                guide::guide(&prefix, mode)
            }
            None => guide::guide(&self.prefix, mode),
        }
    }

    fn rows(&self, app: &App, mode: Mode, native: Option<&Guide>) -> Vec<KeyRow> {
        let Some(chords) = &self.chords else {
            return native.map(native_rows).unwrap_or_default();
        };
        let Some(context) = KeyContext::from_mode(mode) else {
            return Vec::new();
        };
        let candidates = app.keymaps.effective().candidates(context, chords);
        let registry = registry_rows(&candidates);
        let native = native.map(native_rows).unwrap_or_default();
        merge_guide_rows(registry, native)
    }
}

impl App {
    pub(super) fn sync_keyguide(&mut self) -> bool {
        let now = Instant::now();
        if !self.keyguide_enabled {
            return self.clear_keyguide();
        }
        if self.resolver_leader_chords().is_some() {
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
                && cache.keymap_revision == revision
        });
        if !is_cached {
            let guide = pending.native_guide(mode);
            let hint = guide.as_ref().and_then(|guide| guide.hint);
            let rows = pending.rows(self, mode, guide.as_ref());
            if rows.is_empty() && hint.is_none() {
                return self.clear_keyguide();
            }
            self.keyguide_cache = Some(KeyGuideCache {
                prefix: pending.prefix,
                mode,
                breadcrumb: pending.breadcrumb,
                hint,
                rows,
                keymap_revision: revision,
            });
        }
        self.update_keyguide_visibility(now)
    }

    pub(super) fn leader_guide_rows(&self) -> Option<(String, Vec<KeyRow>)> {
        let mode = self.editor.mode();
        let chords = self.resolver_leader_chords()?;
        let pending = PendingGuide {
            prefix: self.keymaps.pending_text()?,
            breadcrumb: chord_breadcrumb(chords.get(1..).unwrap_or(&[])),
            chords: Some(chords.to_vec()),
            is_leader: true,
        };
        let rows = pending.rows(self, mode, None);
        Some((pending.breadcrumb, rows))
    }

    fn resolver_leader_chords(&self) -> Option<&[KeyChord]> {
        let mode = self.editor.mode();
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
                chords: None,
                is_leader: false,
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
            chords: Some(chords.to_vec()),
            is_leader: false,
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

fn native_rows(guide: &Guide) -> Vec<KeyRow> {
    guide
        .rows
        .iter()
        .map(|row| {
            let mut label = row.key.to_string();
            for alias in row.aliases {
                label.push('/');
                label.push(*alias);
            }
            KeyRow::new(label, row.description)
        })
        .collect()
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
