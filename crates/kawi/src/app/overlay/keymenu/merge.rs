use std::cmp::Ordering;

use kawi_tui::frame::KeyRow;

use super::rows::{PluginHintRow, StaticHintRow};
use crate::keymap::{KeyChord, KeyCodeSpec};

struct MergedRow {
    row: KeyRow,
    sort_key: Option<char>,
}

pub(crate) fn merge_key_rows(
    static_rows: Vec<StaticHintRow>,
    plugin_rows: Vec<PluginHintRow>,
) -> Vec<KeyRow> {
    let mut consumed = vec![false; plugin_rows.len()];
    let mut rows = Vec::new();
    for row in static_rows {
        merge_static_row(&mut rows, row, &plugin_rows, &mut consumed);
    }
    let mut unconsumed: Vec<PluginHintRow> = plugin_rows
        .into_iter()
        .zip(&consumed)
        .filter_map(|(row, consumed)| (!consumed).then_some(row))
        .collect();
    unconsumed.sort_by(|left, right| compare_chords(left.chord, right.chord));
    for hint in unconsumed {
        insert_plugin_row(&mut rows, hint);
    }
    rows.into_iter().map(|row| row.row).collect()
}

pub(crate) fn chord_breadcrumb(chords: &[KeyChord]) -> String {
    join_chord_labels(chords)
}

pub(crate) fn resolver_leader_breadcrumb(chords: &[KeyChord]) -> String {
    join_chord_labels(chords.get(1..).unwrap_or(&[]))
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

fn merge_static_row(
    rows: &mut Vec<MergedRow>,
    row: StaticHintRow,
    plugin_rows: &[PluginHintRow],
    consumed: &mut [bool],
) {
    let keys = std::iter::once(row.key).chain(row.aliases.iter().copied());
    let mut remaining = Vec::new();
    let mut shadowed = Vec::new();
    let mut primary_shadowed = false;
    for (position, key) in keys.enumerate() {
        match plugin_index(plugin_rows, consumed, key) {
            Some(index) => {
                consumed[index] = true;
                if position == 0 {
                    primary_shadowed = true;
                }
                shadowed.push(index);
            }
            None => remaining.push(key),
        }
    }
    if !primary_shadowed {
        push_built_in(rows, &remaining, row.description);
        for index in shadowed {
            push_plugin(rows, &plugin_rows[index]);
        }
        return;
    }
    push_plugin(rows, &plugin_rows[shadowed[0]]);
    push_built_in(rows, &remaining, row.description);
    for index in shadowed.into_iter().skip(1) {
        push_plugin(rows, &plugin_rows[index]);
    }
}

fn plugin_index(plugin_rows: &[PluginHintRow], consumed: &[bool], key: char) -> Option<usize> {
    plugin_rows
        .iter()
        .enumerate()
        .find(|(index, row)| !consumed[*index] && plain_chord(row.chord) == Some(key))
        .map(|(index, _)| index)
}

fn push_built_in(rows: &mut Vec<MergedRow>, keys: &[char], description: &'static str) {
    let Some((first, aliases)) = keys.split_first() else {
        return;
    };
    rows.push(MergedRow {
        row: built_in_row(*first, aliases, description),
        sort_key: Some(*first),
    });
}

fn built_in_row(key: char, aliases: &[char], description: &str) -> KeyRow {
    let mut label = key.to_string();
    for alias in aliases {
        label.push('/');
        label.push(*alias);
    }
    KeyRow::new(label, description)
}

fn push_plugin(rows: &mut Vec<MergedRow>, hint: &PluginHintRow) {
    rows.push(MergedRow {
        row: KeyRow::new(hint.chord.display(), hint.description.clone()),
        sort_key: plain_chord(hint.chord),
    });
}

fn insert_plugin_row(rows: &mut Vec<MergedRow>, hint: PluginHintRow) {
    let merged = MergedRow {
        row: KeyRow::new(hint.chord.display(), hint.description),
        sort_key: plain_chord(hint.chord),
    };
    let Some(key) = merged.sort_key else {
        rows.push(merged);
        return;
    };
    let position = rows
        .iter()
        .position(|row| match row.sort_key {
            Some(existing) => compare_chars(key, existing) == Ordering::Less,
            None => true,
        })
        .unwrap_or(rows.len());
    rows.insert(position, merged);
}

fn compare_chords(left: KeyChord, right: KeyChord) -> Ordering {
    match (plain_chord(left), plain_chord(right)) {
        (Some(left), Some(right)) => compare_chars(left, right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.display().cmp(&right.display()),
    }
}

fn compare_chars(left: char, right: char) -> Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(&right))
}

fn join_chord_labels(chords: &[KeyChord]) -> String {
    let mut breadcrumb = String::new();
    for chord in chords {
        if !breadcrumb.is_empty() {
            breadcrumb.push(' ');
        }
        breadcrumb.push_str(&chord.display());
    }
    breadcrumb
}
