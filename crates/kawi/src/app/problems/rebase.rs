use std::path::Path;

use kawi_buffer::TextEdit;
use ropey::Rope;

use super::{EditorText, Problem, Problems, LSP_PREFIX};
use crate::app::position_remap::RemapEdits;

impl Problems {
    pub(in crate::app) fn editor_revision(&self, path: &Path) -> Option<u64> {
        self.editor
            .as_ref()
            .filter(|editor| editor.path == path)
            .map(|editor| editor.revision)
    }

    pub(in crate::app) fn observe_editor(
        &mut self,
        path: Option<&Path>,
        revision: u64,
        rope: Rope,
        edits: Option<Vec<TextEdit>>,
    ) {
        let Some(path) = path else {
            self.editor = None;
            return;
        };
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.path == path && editor.revision == revision)
        {
            return;
        }
        let previous = self.editor.replace(EditorText {
            path: path.to_path_buf(),
            revision,
            rope: rope.clone(),
        });
        let Some(previous) = previous else {
            return;
        };
        if previous.path != path || previous.revision == revision {
            return;
        }
        if let Some(edits) = edits {
            self.rebase_lsp(path, edits, &previous.rope, &rope);
            self.invalidated_lsp.insert(path.to_path_buf());
        } else {
            self.clear_lsp_paths(path);
        }
    }

    fn rebase_lsp(&mut self, path: &Path, edits: Vec<TextEdit>, old: &Rope, new: &Rope) {
        if edits.is_empty() {
            return;
        }
        let remap = RemapEdits::new(edits, new.len_chars());
        let mut changed = false;
        for (key, problems) in &mut self.groups {
            if key.path != path || !key.source.starts_with(LSP_PREFIX) {
                continue;
            }
            for problem in problems {
                shift_problem(problem, &remap, old, new);
                changed = true;
            }
        }
        if changed {
            self.invalidate_index();
        }
    }
}

fn shift_problem(problem: &mut Problem, edits: &RemapEdits, old: &Rope, new: &Rope) {
    let start = offset_for(old, problem.line, problem.column);
    let end = offset_for(old, problem.end_line, problem.end_column).max(start);
    let start = edits.apply(start);
    let end = edits.apply(end).max(start);
    let (line, column) = line_column(new, start);
    let (end_line, end_column) = line_column(new, end);
    problem.line = line;
    problem.column = column;
    problem.end_line = end_line;
    problem.end_column = end_column;
}

fn offset_for(rope: &Rope, line: usize, column: usize) -> usize {
    let line = line
        .saturating_sub(1)
        .min(rope.len_lines().saturating_sub(1));
    let start = rope.line_to_char(line);
    start.saturating_add(column.saturating_sub(1).min(line_len(rope, line)))
}

fn line_column(rope: &Rope, offset: usize) -> (usize, usize) {
    let offset = offset.min(rope.len_chars());
    let line = rope.char_to_line(offset);
    let start = rope.line_to_char(line);
    (
        line.saturating_add(1),
        offset.saturating_sub(start).saturating_add(1),
    )
}

fn line_len(rope: &Rope, line: usize) -> usize {
    let start = rope.line_to_char(line);
    let mut end = if line.saturating_add(1) < rope.len_lines() {
        rope.line_to_char(line.saturating_add(1))
    } else {
        rope.len_chars()
    };
    while end > start && matches!(rope.char(end.saturating_sub(1)), '\n' | '\r') {
        end = end.saturating_sub(1);
    }
    end.saturating_sub(start)
}
