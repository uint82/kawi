use ropey::Rope;

use crate::app::position_remap::RemapEdits;

pub(super) trait Rebase {
    fn rebase(&mut self, edits: &RemapEdits, from: &Rope, to: &Rope);
}

pub(super) fn rebase_items<T: Rebase>(items: &mut [T], edits: &RemapEdits, from: &Rope, to: &Rope) {
    for item in items {
        item.rebase(edits, from, to);
    }
}
