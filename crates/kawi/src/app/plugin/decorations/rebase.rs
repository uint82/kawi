use kawi_buffer::TextEdit;
use ropey::Rope;

pub(super) struct RemapEdits {
    edits: Vec<RemapEdit>,
    new_len: usize,
}

struct RemapEdit {
    start: usize,
    end: usize,
    new_end: usize,
}

impl RemapEdit {
    fn from_text_edit(edit: TextEdit) -> Self {
        let new_end = edit.start.saturating_add(edit.text.chars().count());
        Self {
            start: edit.start,
            end: edit.end,
            new_end,
        }
    }

    fn apply(&self, offset: usize) -> usize {
        if offset < self.start {
            offset
        } else if offset >= self.end {
            offset.saturating_sub(self.end).saturating_add(self.new_end)
        } else {
            self.new_end
        }
    }
}

pub(super) trait Rebase {
    fn rebase(&mut self, edits: &RemapEdits, from: &Rope, to: &Rope);
}

impl RemapEdits {
    pub(super) fn new(edits: Vec<TextEdit>, new_len: usize) -> Self {
        Self {
            edits: edits.into_iter().map(RemapEdit::from_text_edit).collect(),
            new_len,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    pub(super) fn apply(&self, offset: usize) -> usize {
        self.edits
            .iter()
            .fold(offset, |offset, edit| edit.apply(offset))
            .min(self.new_len)
    }
}

pub(super) fn rebase_items<T: Rebase>(items: &mut [T], edits: &RemapEdits, from: &Rope, to: &Rope) {
    for item in items {
        item.rebase(edits, from, to);
    }
}
