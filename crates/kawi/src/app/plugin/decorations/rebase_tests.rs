use kawi_buffer::{Buffer, TextEdit};
use kawi_editor::{Action, Editor};
use kawi_plugin::{Decoration, DecorationScope, DecorationStyle as ProtocolStyle};

use super::tests::{highlight, position, sign, styles, virtual_text};
use super::*;

fn editor(text: &str) -> Editor {
    Editor::new(Buffer::from_string(text))
}

fn publish(decorations: &mut PluginDecorations, editor: &Editor, list: &[Decoration]) {
    let number = editor.buffer_number();
    let snapshot = editor.buffer_snapshot(number).expect("snapshot");
    let revision = editor.buffer_revision_at(number).expect("revision");
    decorations
        .set(
            "demo",
            number,
            DecorationScope::All,
            list,
            DecorationSnapshot {
                rope: &snapshot,
                revision,
            },
            &styles(),
        )
        .unwrap();
}

fn edit(editor: &mut Editor, start: usize, end: usize, text: &str) {
    let number = editor.buffer_number();
    let revision = editor.buffer_revision_at(number).expect("revision");
    editor
        .apply_text_edits_at_revision(
            revision,
            &[TextEdit {
                start,
                end,
                text: text.to_string(),
            }],
        )
        .unwrap();
}

fn marker_decorations() -> Vec<Decoration> {
    vec![
        highlight(position(1, 0), position(1, 4), ProtocolStyle::Info),
        virtual_text(1, "note", ProtocolStyle::Muted),
        sign(1, "!", ProtocolStyle::Error),
    ]
}

#[test]
fn open_line_above_shifts_visual_decorations_down() {
    let mut editor = editor("alpha\nTODO\nomega\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(&mut decorations, &editor, &marker_decorations());
    editor.apply(Action::MoveDown);
    editor.apply(Action::OpenLineAbove);
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[1, 2]);
    assert_eq!(spans.len(), 1);
    assert_eq!((spans[0].row, spans[0].start, spans[0].end), (2, 0, 4));
    assert_eq!(decorations.virtual_texts(number, &[1, 2])[1].len(), 1);
    assert!(decorations.signs(number, &[1, 2])[1].is_some());
}

#[test]
fn open_line_below_leaves_earlier_decorations_in_place() {
    let mut editor = editor("alpha\nTODO\nomega\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(
        &mut decorations,
        &editor,
        &[
            highlight(position(0, 0), position(0, 4), ProtocolStyle::Info),
            virtual_text(0, "note", ProtocolStyle::Muted),
            sign(0, "!", ProtocolStyle::Error),
        ],
    );
    editor.apply(Action::OpenLineBelow);
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[0, 1]);
    assert_eq!((spans[0].row, spans[0].start, spans[0].end), (0, 0, 4));
    assert_eq!(decorations.virtual_texts(number, &[0, 1])[0].len(), 1);
    assert!(decorations.signs(number, &[0, 1])[0].is_some());
    assert!(decorations.signs(number, &[0, 1])[1].is_none());
}

#[test]
fn insertions_before_a_highlight_shift_its_columns() {
    let mut editor = editor("alpha beta\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(
        &mut decorations,
        &editor,
        &[highlight(
            position(0, 6),
            position(0, 10),
            ProtocolStyle::Info,
        )],
    );
    edit(&mut editor, 0, 0, "XX ");
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[0]);
    assert_eq!((spans[0].start, spans[0].end), (9, 13));
}

#[test]
fn insertion_at_highlight_start_pushes_it_right() {
    let mut editor = editor("alpha\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(
        &mut decorations,
        &editor,
        &[highlight(
            position(0, 2),
            position(0, 5),
            ProtocolStyle::Info,
        )],
    );
    edit(&mut editor, 2, 2, "X");
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[0]);
    assert_eq!((spans[0].start, spans[0].end), (3, 6));
}

#[test]
fn deletion_inside_a_highlight_collapses_it() {
    let mut editor = editor("alpha beta\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(
        &mut decorations,
        &editor,
        &[highlight(
            position(0, 6),
            position(0, 10),
            ProtocolStyle::Info,
        )],
    );
    edit(&mut editor, 6, 10, "");
    assert!(decorations.rebase(&editor));
    assert!(decorations.spans(number, &[0]).is_empty());
}

#[test]
fn unicode_insertions_rebase_by_character_column() {
    let mut editor = editor("éé TODO\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(
        &mut decorations,
        &editor,
        &[highlight(
            position(0, 5),
            position(0, 9),
            ProtocolStyle::Info,
        )],
    );
    edit(&mut editor, 0, 0, "é");
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[0]);
    assert_eq!((spans[0].start, spans[0].end), (4, 8));
}

#[test]
fn multiple_edits_since_the_anchor_are_rebased_together() {
    let mut editor = editor("zero\nTODO\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(&mut decorations, &editor, &marker_decorations());
    edit(&mut editor, 0, 0, "new\n");
    edit(&mut editor, 0, 0, "more\n");
    assert!(decorations.rebase(&editor));
    let spans = decorations.spans(number, &[1, 2, 3]);
    assert_eq!((spans[0].row, spans[0].start, spans[0].end), (3, 0, 4));
    assert_eq!(decorations.virtual_texts(number, &[1, 2, 3])[2].len(), 1);
}

#[test]
fn undo_restores_rebased_decorations() {
    let mut editor = editor("alpha\nTODO\nomega\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(&mut decorations, &editor, &marker_decorations());
    editor.apply(Action::OpenLineAbove);
    assert!(decorations.rebase(&editor));
    assert_eq!(decorations.spans(number, &[2])[0].row, 2);
    assert!(editor.undo());
    assert!(decorations.rebase(&editor));
    assert_eq!(decorations.spans(number, &[1])[0].row, 1);
}

#[test]
fn expired_edit_history_drops_stale_decorations() {
    let mut editor = editor("alpha\nTODO\n");
    let number = editor.buffer_number();
    let mut decorations = PluginDecorations::default();
    publish(&mut decorations, &editor, &marker_decorations());
    for _ in 0..65 {
        edit(&mut editor, 0, 0, "x");
    }
    assert!(decorations.rebase(&editor));
    assert!(decorations.spans(number, &[0, 1, 2]).is_empty());
    assert!(decorations
        .virtual_texts(number, &[0, 1, 2])
        .iter()
        .all(|row| row.is_empty()));
    assert!(!decorations.has_signs(number));
}

#[test]
fn unchanged_revision_skips_rebase() {
    let editor = editor("alpha\nTODO\n");
    let mut decorations = PluginDecorations::default();
    publish(&mut decorations, &editor, &marker_decorations());
    assert!(!decorations.rebase(&editor));
}
