use kawi_editor::Mode;
use kawi_plugin::{RegisteredCommand, RegisteredKeymap};

use super::PLUGIN;
use crate::app::App;

#[derive(Debug, PartialEq, Eq)]
struct UndoState {
    sequence: u64,
    changes: usize,
    save_marker: Option<u64>,
    current: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Snapshot {
    text: Vec<String>,
    revision: u64,
    cursor: (usize, usize),
    selection: Option<((usize, usize), (usize, usize))>,
    mode: Mode,
    undo: Vec<UndoState>,
    commands: Vec<RegisteredCommand>,
    keymaps: Vec<RegisteredKeymap>,
}

pub fn snapshot(app: &App) -> Snapshot {
    Snapshot {
        text: app.editor.text_lines(),
        revision: app.editor.buffer_revision(),
        cursor: app.cursor_position(),
        selection: app.editor_selection(),
        mode: app.editor.mode(),
        undo: app
            .editor
            .undo_leaves()
            .into_iter()
            .map(|leaf| UndoState {
                sequence: leaf.sequence,
                changes: leaf.changes,
                save_marker: leaf.save_marker,
                current: leaf.current,
            })
            .collect(),
        commands: app.plugins.registered_commands(PLUGIN),
        keymaps: app.plugins.registered_keymaps(PLUGIN),
    }
}
