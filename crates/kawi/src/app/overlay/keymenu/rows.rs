use kawi_editor::Mode;

use super::merge::plain_chord;
use crate::app::App;
use crate::keymap::{Binding, BindingSource, KeyChord, KeyContext};
use crate::leader::{self, LeaderPath};
use crate::vim::guide::{Guide, GuideRow};

pub(crate) struct StaticHintRow {
    pub(super) key: char,
    pub(super) aliases: &'static [char],
    pub(super) description: &'static str,
}

pub(crate) struct PluginHintRow {
    pub(super) chord: KeyChord,
    pub(super) description: String,
}

struct Candidate<'a> {
    chord: KeyChord,
    binding: &'a Binding,
    remaining: usize,
}

pub(crate) fn static_leader_rows(path: LeaderPath, visual: bool) -> Vec<StaticHintRow> {
    match path {
        LeaderPath::Root => leader::groups(visual)
            .map(|group| StaticHintRow {
                key: group.key,
                aliases: &[],
                description: group.label,
            })
            .collect(),
        LeaderPath::Group(group) => group
            .commands
            .iter()
            .map(|command| StaticHintRow {
                key: command.key,
                aliases: command.aliases,
                description: command.label,
            })
            .collect(),
    }
}

pub(crate) fn static_guide_rows(guide: Guide) -> Vec<StaticHintRow> {
    guide.rows.into_iter().map(StaticHintRow::from).collect()
}

pub(crate) fn resolver_leader_path(chords: &[KeyChord], visual: bool) -> Option<LeaderPath> {
    let (_, rest) = chords.split_first()?;
    if rest.is_empty() {
        return Some(LeaderPath::Root);
    }
    let [group_key] = rest else {
        return None;
    };
    let group = leader::group(plain_chord(*group_key)?)?;
    if visual && !group.visual {
        return None;
    }
    Some(LeaderPath::Group(group))
}

pub(crate) fn plugin_hint_rows(app: &App, mode: Mode, prefix: &[KeyChord]) -> Vec<PluginHintRow> {
    let Some(context) = KeyContext::from_mode(mode) else {
        return Vec::new();
    };
    let mut candidates: Vec<Candidate<'_>> = Vec::new();
    for binding in app.keymaps.bindings() {
        if !is_matching_hint(binding, context, prefix) {
            continue;
        }
        let remaining = binding.keys.len() - prefix.len();
        let Some(chord) = binding.keys.get(prefix.len()).copied() else {
            continue;
        };
        push_candidate(&mut candidates, chord, binding, remaining);
    }
    candidates
        .into_iter()
        .map(|candidate| PluginHintRow {
            chord: candidate.chord,
            description: binding_description(app, candidate.binding),
        })
        .collect()
}

fn is_matching_hint(binding: &Binding, context: KeyContext, prefix: &[KeyChord]) -> bool {
    binding.source == BindingSource::Plugin
        && binding.mode == context
        && binding.keys.len() > prefix.len()
        && binding.keys.starts_with(prefix)
}

fn push_candidate<'a>(
    candidates: &mut Vec<Candidate<'a>>,
    chord: KeyChord,
    binding: &'a Binding,
    remaining: usize,
) {
    let Some(existing) = candidates
        .iter_mut()
        .find(|candidate| candidate.chord == chord)
    else {
        candidates.push(Candidate {
            chord,
            binding,
            remaining,
        });
        return;
    };
    if remaining < existing.remaining {
        *existing = Candidate {
            chord,
            binding,
            remaining,
        };
    }
}

fn binding_description(app: &App, binding: &Binding) -> String {
    if let Some(description) = non_empty(binding.description.as_deref()) {
        return description.to_string();
    }
    if let Some(spec) = app.commands.spec(binding.command) {
        if let Some(description) = non_empty(Some(spec.description.as_str())) {
            return description.to_string();
        }
        if let Some(name) = non_empty(Some(spec.name.as_str())) {
            return name.to_string();
        }
    }
    binding.keys.to_string()
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

impl From<GuideRow> for StaticHintRow {
    fn from(row: GuideRow) -> Self {
        Self {
            key: row.key,
            aliases: row.aliases,
            description: row.description,
        }
    }
}
