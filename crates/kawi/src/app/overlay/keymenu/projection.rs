use kawi_tui::frame::KeyRow;

use crate::keymap::{BindingSource, Candidate, KeyChord, KeyCodeSpec};

pub(crate) fn chord_breadcrumb(chords: &[KeyChord]) -> String {
    chords
        .iter()
        .map(|chord| chord.display())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn plain_chord(chord: KeyChord) -> Option<char> {
    if chord.ctrl || chord.alt {
        return None;
    }
    match chord.code {
        KeyCodeSpec::Char(character) => Some(character),
        _ => None,
    }
}

pub(crate) fn registry_rows(candidates: &[Candidate<'_>]) -> Vec<KeyRow> {
    let mut regular = Vec::new();
    let mut plugin = Vec::new();
    for candidate in candidates {
        let key = candidate
            .keys
            .iter()
            .map(|chord| chord.display())
            .collect::<Vec<_>>()
            .join("/");
        let row = KeyRow::new(key, candidate.description);
        let sort_key = candidate.keys.first().and_then(|chord| plain_chord(*chord));
        if candidate.source == BindingSource::Plugin {
            plugin.push((row, sort_key));
        } else {
            regular.push((row, sort_key));
        }
    }
    plugin.sort_by(|left, right| compare_optional_chars(left.1, right.1));
    for (row, sort_key) in plugin {
        let position = match sort_key {
            Some(key) => regular
                .iter()
                .position(|(_, existing)| match existing {
                    Some(existing) => compare_chars(key, *existing).is_lt(),
                    None => true,
                })
                .unwrap_or(regular.len()),
            None => regular.len(),
        };
        regular.insert(position, (row, sort_key));
    }
    regular.into_iter().map(|(row, _)| row).collect()
}

fn compare_optional_chars(left: Option<char>, right: Option<char>) -> std::cmp::Ordering {
    match (left, right) {
        (Some(left), Some(right)) => compare_chars(left, right),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

fn compare_chars(left: char, right: char) -> std::cmp::Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(&right))
}

pub(crate) fn merge_guide_rows(registry: Vec<KeyRow>, native: Vec<KeyRow>) -> Vec<KeyRow> {
    let mut emitted = vec![false; registry.len()];
    let mut rows = Vec::new();
    for row in native {
        let keys = row.key.split('/').collect::<Vec<_>>();
        let Some(primary) = keys.first() else {
            continue;
        };
        if let Some(index) = registry
            .iter()
            .position(|candidate| candidate.key.split('/').any(|key| key == *primary))
        {
            if !emitted[index] {
                rows.push(registry[index].clone());
                emitted[index] = true;
            }
            continue;
        }
        let remaining = keys
            .iter()
            .skip(1)
            .filter(|alias| {
                !registry
                    .iter()
                    .any(|candidate| candidate.key.split('/').any(|key| key == **alias))
            })
            .copied()
            .collect::<Vec<_>>();
        let key = if remaining.is_empty() {
            (*primary).to_string()
        } else {
            format!("{primary}/{}", remaining.join("/"))
        };
        rows.push(KeyRow::new(key, row.description));
    }
    for (index, row) in registry.into_iter().enumerate() {
        if !emitted[index] {
            rows.push(row);
        }
    }
    rows
}
