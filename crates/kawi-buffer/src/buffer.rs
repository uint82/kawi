use anyhow::{Context, Result};
use ropey::Rope;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::change::{BufferChange, BufferChangeOrigin, TextPosition};
use crate::diff::diff_ropes;
use crate::history::History;
use crate::history_persist::PersistedHistory;
use crate::line_adjust::{self, LineAdjust};
use crate::line_ending::{self, LineEnding};
use crate::load;
use crate::text_edit::{ordered_edits, validate_text_edits, TextEdit, TextEditError};
use crate::unicode;
use crate::write;

mod graphemes;
mod undo_tree;

const EDIT_HISTORY_REVISIONS: usize = 64;
const EDIT_HISTORY_BYTES: usize = 1024 * 1024;

struct EditBatch {
    revision: u64,
    bytes: usize,
    edits: Vec<TextEdit>,
}

pub struct Buffer {
    id: String,
    rope: Rope,
    pub path: Option<String>,
    history: History,
    revision: u64,
    line_changes: u64,
    adjustments: Vec<LineAdjust>,
    changes: Vec<BufferChange>,
    pending_edits: Vec<TextEdit>,
    edit_history: VecDeque<EditBatch>,
    edit_history_base: u64,
    edit_history_bytes: usize,
    origin: BufferChangeOrigin,
    readonly: bool,
    internal: bool,
    directory: bool,
    scratch: bool,
    source_hash: Option<[u8; 32]>,
    line_ending: LineEnding,
}

impl Buffer {
    pub fn from_string(s: &str) -> Self {
        Self::from_string_with_id(s, next_id())
    }

    pub fn from_string_with_id(s: &str, id: String) -> Self {
        Self::build(id, s, LineEnding::detect(s))
    }

    fn build(id: String, text: &str, line_ending: LineEnding) -> Self {
        Self::from_rope(
            id,
            Rope::from_str(&line_ending::normalize(text)),
            line_ending,
        )
    }

    fn from_rope(id: String, rope: Rope, line_ending: LineEnding) -> Self {
        Self {
            id,
            rope,
            path: None,
            history: History::new(),
            revision: 0,
            line_changes: 0,
            adjustments: Vec::new(),
            changes: Vec::new(),
            pending_edits: Vec::new(),
            edit_history: VecDeque::new(),
            edit_history_base: 0,
            edit_history_bytes: 0,
            origin: BufferChangeOrigin::User,
            readonly: false,
            internal: false,
            directory: false,
            scratch: false,
            source_hash: None,
            line_ending,
        }
    }

    fn from_loaded(path: &str, loaded: load::LoadedText) -> Self {
        let mut buffer = Self::from_rope(next_id(), loaded.rope, loaded.line_ending);
        buffer.path = Some(path.to_string());
        buffer.source_hash = loaded.source_hash;
        buffer
    }

    pub fn from_file(path: &str) -> Result<Self> {
        let loaded =
            load::read_file(Path::new(path)).with_context(|| format!("failed to open {path}"))?;
        Ok(Self::from_loaded(path, loaded))
    }

    pub fn open(path: &str) -> Result<Self> {
        match load::read_file(Path::new(path)) {
            Ok(loaded) => Ok(Self::from_loaded(path, loaded)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut buffer = Self::from_string("");
                buffer.path = Some(path.to_string());
                Ok(buffer)
            }
            Err(error) => Err(error).with_context(|| format!("failed to open {path}")),
        }
    }

    pub fn reload_from_disk(&mut self) -> Result<()> {
        if self.readonly {
            return Ok(());
        }
        let Some(path) = self.path.clone() else {
            anyhow::bail!("no file name");
        };
        let (rope, line_ending, source_hash) = match load::read_file(Path::new(&path)) {
            Ok(loaded) => (loaded.rope, loaded.line_ending, loaded.source_hash),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                (Rope::new(), LineEnding::Lf, None)
            }
            Err(error) => {
                return Err(error).with_context(|| format!("failed to open {path}"));
            }
        };
        self.line_ending = line_ending;
        let old = std::mem::replace(&mut self.rope, rope);
        self.record_rope_diff(&old);
        self.source_hash = source_hash;
        self.touch();
        Ok(())
    }

    pub fn mark_clean(&mut self) {
        self.history.mark_clean();
    }

    pub fn reset_history(&mut self) {
        self.history = History::new();
    }

    pub fn apply_text_edits(&mut self, edits: &[TextEdit]) -> Result<(), TextEditError> {
        validate_text_edits(self.rope.len_chars(), edits)?;
        if self.readonly {
            return Ok(());
        }
        let ordered = ordered_edits(edits)?;
        let Some(first) = ordered.first() else {
            self.touch();
            return Ok(());
        };
        let start = first.start;
        let old_end = ordered.last().map_or(start, |edit| edit.end);
        let mut replacement = String::new();
        let mut cursor = start;
        for edit in ordered {
            replacement.push_str(&self.rope.slice(cursor..edit.start).to_string());
            replacement.push_str(&edit.text);
            cursor = edit.end;
        }
        let replacement = line_ending::normalize(&replacement);
        self.record_change(start, old_end, &replacement);
        self.rope.remove(start..old_end);
        self.rope.insert(start, &replacement);
        self.touch();
        Ok(())
    }

    pub fn replace_all(&mut self, text: &str) {
        if self.readonly {
            return;
        }
        self.replace_rope(Rope::from_str(&line_ending::normalize(text)));
    }

    pub fn replace_rope(&mut self, text: Rope) {
        if self.readonly {
            return;
        }
        let old = std::mem::replace(&mut self.rope, text);
        self.record_rope_diff(&old);
        self.touch();
    }

    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    pub fn source_hash(&self) -> Option<[u8; 32]> {
        self.source_hash
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn export_history(&self, row: usize, col: usize) -> PersistedHistory {
        self.history.export(&self.rope, row, col, self.line_changes)
    }

    pub fn import_history(&mut self, history: &PersistedHistory) -> bool {
        let Some(history) = History::from_persisted(&self.rope, history) else {
            return false;
        };
        self.history = history;
        true
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    pub fn is_internal(&self) -> bool {
        self.internal
    }

    pub fn set_internal(&mut self, internal: bool) {
        self.internal = internal;
    }

    pub fn is_directory(&self) -> bool {
        self.directory
    }

    pub fn is_scratch(&self) -> bool {
        self.scratch
    }

    pub fn set_scratch(&mut self, scratch: bool) {
        self.scratch = scratch;
    }

    pub fn set_directory(&mut self, directory: bool) {
        self.directory = directory;
    }

    pub fn replace_internal_text(&mut self, name: &str, text: &str) -> bool {
        if !self.internal {
            return false;
        }
        let old = std::mem::replace(
            &mut self.rope,
            Rope::from_str(&line_ending::normalize(text)),
        );
        let previous = std::mem::replace(&mut self.origin, BufferChangeOrigin::ExternalReload);
        self.record_rope_diff(&old);
        self.origin = previous;
        self.path = Some(name.to_string());
        self.history = History::new();
        self.advance_revision();
        self.line_changes = 0;
        self.adjustments.clear();
        self.source_hash = None;
        true
    }

    pub fn has_path(&self) -> bool {
        self.path.is_some()
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn set_id(&mut self, id: String) {
        self.id = id;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        if self.readonly {
            return;
        }
        self.advance_revision();
    }

    fn advance_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.flush_edits();
    }

    fn flush_edits(&mut self) {
        if self.pending_edits.is_empty() {
            return;
        }
        let edits = std::mem::take(&mut self.pending_edits);
        let bytes = edits.iter().map(|edit| edit.text.len()).sum();
        if self.edit_history.is_empty() {
            self.edit_history_base = self.revision.wrapping_sub(1);
        }
        self.edit_history.push_back(EditBatch {
            revision: self.revision,
            bytes,
            edits,
        });
        self.edit_history_bytes += bytes;
        self.trim_edits();
    }

    fn trim_edits(&mut self) {
        while self.edit_history.len() > EDIT_HISTORY_REVISIONS
            || self.edit_history_bytes > EDIT_HISTORY_BYTES
        {
            let Some(batch) = self.edit_history.pop_front() else {
                break;
            };
            self.edit_history_base = batch.revision;
            self.edit_history_bytes -= batch.bytes;
        }
    }

    pub fn text_edits_since(&self, revision: u64) -> Option<Vec<TextEdit>> {
        if revision == self.revision {
            return Some(Vec::new());
        }
        if revision > self.revision || revision < self.edit_history_base {
            return None;
        }
        let mut edits = Vec::new();
        for batch in &self.edit_history {
            if batch.revision > revision {
                edits.extend(batch.edits.iter().cloned());
            }
        }
        Some(edits)
    }

    pub fn len(&self) -> usize {
        line_adjust::logical_line_count(&self.rope)
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    pub fn line(&self, row: usize) -> Option<String> {
        self.line_cow(row).map(std::borrow::Cow::into_owned)
    }

    pub fn line_cow(&self, row: usize) -> Option<std::borrow::Cow<'_, str>> {
        if self.rope.len_chars() == 0 {
            return if row == 0 {
                Some(std::borrow::Cow::Borrowed(""))
            } else {
                None
            };
        }
        if row >= self.len() {
            return None;
        }
        match self.rope.line(row).as_str() {
            Some(text) => Some(strip_ending(text)),
            None => Some(std::borrow::Cow::Owned(strip_owned(
                self.rope.line(row).to_string(),
            ))),
        }
    }

    pub fn line_len(&self, row: usize) -> usize {
        self.line_cow(row).map_or(0, |line| line.chars().count())
    }

    pub fn line_count(&self) -> usize {
        self.len()
    }

    pub fn max_cursor_row(&self) -> usize {
        self.len().saturating_sub(1)
    }

    pub fn window_lines(&self, top: usize, height: usize) -> Vec<String> {
        (top..top.saturating_add(height))
            .filter_map(|row| self.line(row))
            .collect()
    }

    pub fn text_lines(&self) -> Vec<String> {
        self.rope
            .lines()
            .take(self.len())
            .map(|line| match line.as_str() {
                Some(text) => strip_ending(text).into_owned(),
                None => strip_owned(line.to_string()),
            })
            .collect()
    }

    pub fn line_slices(&self) -> ropey::iter::Lines<'_> {
        self.rope.lines()
    }

    pub fn rope_slice(&self) -> ropey::RopeSlice<'_> {
        self.rope.slice(..)
    }

    pub fn total_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn snapshot(&self) -> Rope {
        self.rope.clone()
    }

    pub fn content_hash(&self) -> u64 {
        let mut hasher = crate::hash::ContentHasher::new();
        for chunk in self.rope.chunks() {
            hasher.write(chunk.as_bytes());
        }
        hasher.finish()
    }

    pub fn char_index_of(&self, row: usize, col: usize) -> usize {
        self.position_to_char(row, col)
    }

    pub fn position_of_char(&self, char_index: usize) -> (usize, usize) {
        if self.rope.len_chars() == 0 {
            return (0, 0);
        }
        let idx = char_index.min(self.rope.len_chars());
        let row = self.rope.char_to_line(idx);
        let col = idx.saturating_sub(self.rope.line_to_char(row));
        (row, col)
    }

    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    pub fn begin_change(&mut self) {
        if self.readonly {
            return;
        }
        self.history.begin_change();
    }

    pub fn end_change(&mut self) {
        self.history.end_change();
    }

    pub fn checkpoint(&mut self, row: usize, col: usize) {
        if self.readonly {
            return;
        }
        self.history
            .checkpoint(&self.rope, row, col, self.line_changes);
    }

    pub fn maybe_checkpoint(&mut self, row: usize, col: usize) {
        if self.readonly {
            return;
        }
        self.history
            .maybe_checkpoint(&self.rope, row, col, self.line_changes);
    }

    pub fn undo(&mut self, row: usize, col: usize) -> Option<(usize, usize)> {
        if self.readonly {
            return None;
        }
        let old = self.rope.clone();
        let previous = std::mem::replace(&mut self.origin, BufferChangeOrigin::Undo);
        let Some((restored, adjust)) =
            self.history
                .undo(&mut self.rope, row, col, self.line_changes)
        else {
            self.origin = previous;
            return None;
        };
        self.record_rope_diff(&old);
        self.origin = previous;
        self.push_adjustment(adjust);
        self.touch();
        Some(restored)
    }

    pub fn redo(&mut self, row: usize, col: usize) -> Option<(usize, usize)> {
        if self.readonly {
            return None;
        }
        let old = self.rope.clone();
        let previous = std::mem::replace(&mut self.origin, BufferChangeOrigin::Undo);
        let Some((restored, adjust)) =
            self.history
                .redo(&mut self.rope, row, col, self.line_changes)
        else {
            self.origin = previous;
            return None;
        };
        self.record_rope_diff(&old);
        self.origin = previous;
        self.push_adjustment(adjust);
        self.touch();
        Some(restored)
    }

    pub fn redo_keep_cursor(&mut self, row: usize, col: usize) -> bool {
        if self.readonly {
            return false;
        }
        let old = self.rope.clone();
        let previous = std::mem::replace(&mut self.origin, BufferChangeOrigin::Undo);
        let Some((_, adjust)) = self
            .history
            .redo(&mut self.rope, row, col, self.line_changes)
        else {
            self.origin = previous;
            return false;
        };
        self.record_rope_diff(&old);
        self.origin = previous;
        self.push_adjustment(adjust);
        self.touch();
        true
    }

    pub fn take_line_adjustments(&mut self) -> Vec<LineAdjust> {
        std::mem::take(&mut self.adjustments)
    }

    pub fn take_changes(&mut self) -> Vec<BufferChange> {
        std::mem::take(&mut self.changes)
    }

    pub fn set_change_origin(&mut self, origin: BufferChangeOrigin) {
        self.origin = origin;
    }

    fn record_change(&mut self, start: usize, end: usize, text: &str) {
        let start = start.min(self.rope.len_chars());
        let end = end.min(self.rope.len_chars()).max(start);
        let start_position = self.text_position(start);
        let end_position = self.text_position(end);
        let text = text.to_string();
        self.changes.push(BufferChange {
            start: start_position,
            end: end_position,
            text: text.clone(),
            origin: self.origin.clone(),
        });
        if start != end || !text.is_empty() {
            self.pending_edits.push(TextEdit { start, end, text });
        }
    }

    fn text_position(&self, index: usize) -> TextPosition {
        let index = index.min(self.rope.len_chars());
        let line = self.rope.char_to_line(index);
        TextPosition {
            line,
            byte_column: self.rope.char_to_byte(index) - self.rope.line_to_byte(line),
        }
    }

    fn record_rope_diff(&mut self, old: &Rope) {
        let Some(change) = diff_ropes(old, &self.rope) else {
            return;
        };
        let text = self.rope.slice(change.start..change.new_end).to_string();
        let start = old.char_to_line(change.start);
        let end = old.char_to_line(change.old_end);
        let start_position = TextPosition {
            line: start,
            byte_column: old.char_to_byte(change.start) - old.line_to_byte(start),
        };
        let end_position = TextPosition {
            line: end,
            byte_column: old.char_to_byte(change.old_end) - old.line_to_byte(end),
        };
        self.changes.push(BufferChange {
            start: start_position,
            end: end_position,
            text: text.clone(),
            origin: self.origin.clone(),
        });
        self.pending_edits.push(TextEdit {
            start: change.start,
            end: change.old_end,
            text,
        });
    }

    fn push_adjustment(&mut self, adjust: Option<LineAdjust>) {
        if let Some(adjust) = adjust {
            self.adjustments.push(adjust);
            self.line_changes = self.line_changes.wrapping_add(1);
        }
    }

    pub fn insert_char(&mut self, row: usize, col: usize, ch: char) {
        self.ensure_line_exists(row);
        let idx = self.position_to_char(row, col);
        self.insert_text(idx, &ch.to_string());
        self.touch();
    }

    pub fn insert_newline(&mut self, row: usize, col: usize) {
        self.keep_final_newline(row);
        self.ensure_line_exists(row);
        let idx = self.position_to_char(row, col);
        self.insert_text(idx, "\n");
        self.touch();
    }

    fn ensure_trailing_newline(&mut self) {
        if self.ends_with_newline() {
            return;
        }
        let end = self.rope.len_chars();
        self.insert_text(end, "\n");
    }

    fn keep_final_newline(&mut self, end_row: usize) {
        if end_row.saturating_add(1) >= self.len() {
            self.ensure_trailing_newline();
        }
    }

    pub fn delete_backward(&mut self, row: usize, col: usize) -> (usize, usize) {
        if row >= self.len() {
            return (row, col);
        }
        let col = col.min(self.line_len(row));
        if col > 0 {
            let start_col = self.prev_grapheme_col(row, col);
            let start = self.position_to_char(row, start_col);
            let end = self.position_to_char(row, col);
            self.remove_text(start, end);
            self.touch();
            return (row, start_col);
        }
        self.delete_at_line_start(row)
    }

    pub fn delete_forward(&mut self, row: usize, col: usize) {
        if row >= self.len() {
            return;
        }
        let width = self.line_len(row);
        if col < width {
            let start_col = self.snap_col(row, col);
            let end_col = self
                .line_cow(row)
                .map_or(start_col, |line| unicode::cluster_end(&line, col));
            let start = self.position_to_char(row, start_col);
            let end = self.position_to_char(row, end_col);
            self.remove_text(start, end);
            self.touch();
            return;
        }
        self.delete_at_line_end(row);
    }

    pub fn delete_line(&mut self, row: usize) {
        if self.len() <= 1 {
            self.remove_row_range(0, 0);
            return;
        }
        self.remove_row_range(row, row);
    }

    pub fn line_text(&self, row: usize) -> String {
        self.line(row).unwrap_or_default()
    }

    pub fn clear_line(&mut self, row: usize) {
        if row >= self.len() {
            return;
        }
        let start = self.line_start_char(row);
        let end = start.saturating_add(self.line_len(row));
        if start < end {
            self.keep_final_newline(row);
            self.remove_text(start, end);
            self.touch();
        }
    }

    pub fn insert_start_col(&self, row: usize) -> usize {
        match self.line(row) {
            Some(line) => start_col_of(&line),
            None => 0,
        }
    }

    pub fn paste_lines_below(&mut self, row: usize, lines: &[String]) -> usize {
        self.ensure_trailing_newline();
        let row = row.min(self.len().saturating_sub(1));
        let at = self.line_end_char(row);
        let mut composed = String::new();
        for line in lines {
            composed.push('\n');
            composed.push_str(line);
        }
        self.insert_text(at.min(self.rope.len_chars()), &composed);
        self.touch();
        row.saturating_add(1)
    }

    pub fn paste_lines_above(&mut self, row: usize, lines: &[String]) -> usize {
        self.ensure_trailing_newline();
        let row = row.min(self.len().saturating_sub(1));
        let at = self.line_start_char(row);
        let mut composed = String::new();
        for line in lines {
            composed.push_str(line);
            composed.push('\n');
        }
        self.insert_text(at.min(self.rope.len_chars()), &composed);
        self.touch();
        row
    }

    pub fn range_text(
        &self,
        start_row: usize,
        start_col: usize,
        end_row: usize,
        end_col: usize,
    ) -> String {
        let start_col = self.snap_col(start_row, start_col);
        let line_width = self.line_len(end_row);
        let start = self.position_to_char(start_row, start_col);
        let end = if end_col >= line_width {
            self.position_to_char(end_row, line_width)
                .saturating_add(1)
                .min(self.rope.len_chars())
        } else {
            let end_col = self
                .line_cow(end_row)
                .map_or(end_col, |line| unicode::cluster_end(&line, end_col));
            self.position_to_char(end_row, end_col)
        };
        self.rope.slice(start.min(end)..end.max(start)).to_string()
    }

    pub fn span_text(
        &self,
        start_row: usize,
        start_col: usize,
        end_row: usize,
        end_col: usize,
    ) -> String {
        let start_col = self.snap_col(start_row, start_col);
        let end_col = self
            .line_cow(end_row)
            .map_or(end_col, |line| unicode::snap_end(&line, end_col));
        let start = self.position_to_char(start_row, start_col);
        let end = self.position_to_char(end_row, end_col);
        self.rope.slice(start.min(end)..end.max(start)).to_string()
    }

    pub fn indent_end(&self, row: usize) -> usize {
        match self.line_cow(row) {
            None => 0,
            Some(line) => line
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .count(),
        }
    }

    pub fn indent_width(&self, row: usize, tabstop: usize) -> usize {
        match self.line_cow(row) {
            None => 0,
            Some(line) => indent_width_of(&line, tabstop),
        }
    }

    pub fn screen_col(&self, row: usize, col: usize, tabstop: usize) -> usize {
        let mut screen: usize = 0;
        if let Some(line) = self.line_cow(row) {
            for grapheme in unicode::graphemes(&line) {
                if grapheme.start() >= col {
                    break;
                }
                screen =
                    screen.saturating_add(unicode::cluster_width(grapheme.text(), screen, tabstop));
            }
        }
        screen
    }

    pub fn line_screen_width(&self, row: usize, tabstop: usize) -> usize {
        self.screen_col(row, self.line_len(row), tabstop)
    }

    pub fn char_at(&self, row: usize, col: usize) -> Option<char> {
        self.line_cow(row)?.chars().nth(col)
    }

    pub fn char_col(&self, row: usize, screen: usize, tabstop: usize) -> usize {
        let mut screen_pos = 0;
        let mut found = 0;
        if let Some(line) = self.line_cow(row) {
            for grapheme in unicode::graphemes(&line) {
                if screen_pos > screen {
                    break;
                }
                found = grapheme.start();
                screen_pos = screen_pos.saturating_add(unicode::cluster_width(
                    grapheme.text(),
                    screen_pos,
                    tabstop,
                ));
            }
        }
        found
    }

    pub fn shift_case_range(
        &mut self,
        start_row: usize,
        start_col: usize,
        end_row: usize,
        end_col: usize,
        shift: fn(char) -> char,
    ) {
        if start_row >= self.len() {
            return;
        }
        let end_row = end_row.min(self.len().saturating_sub(1));
        let start_col = self.snap_col(start_row, start_col);
        let end_col = self
            .line_cow(end_row)
            .map_or(end_col, |line| unicode::cluster_end(&line, end_col));
        let start = self.position_to_char(start_row, start_col);
        let end = self.position_to_char(end_row, end_col);
        if start >= end {
            return;
        }
        let mapped: String = self.rope.slice(start..end).chars().map(shift).collect();
        self.rewrite_text(start, end, &mapped);
        self.touch();
    }

    pub fn lines_text(&self, first: usize, last: usize) -> String {
        if first >= self.len() {
            return String::new();
        }
        let last = last.min(self.len().saturating_sub(1));
        if first > last {
            return String::new();
        }
        let start = self.line_start_char(first);
        let end = self.position_to_char(last, self.line_len(last));
        self.rope.slice(start..end.max(start)).to_string()
    }

    pub fn delete_lines(&mut self, first: usize, last: usize) {
        self.remove_row_range(first, last);
    }

    pub fn replace_lines(&mut self, first: usize, last: usize, text: &str) {
        if first >= self.len() {
            return;
        }
        let last = last.min(self.len().saturating_sub(1));
        if first > last {
            return;
        }
        let start = self.line_start_char(first);
        let end = self.position_to_char(last, self.line_len(last));
        self.rewrite_text(start, end, text);
        self.touch();
    }

    fn line_span_range(&self, first: usize, last: usize) -> Option<(usize, usize)> {
        if first >= self.len() {
            return None;
        }
        let last = last.min(self.len().saturating_sub(1));
        if first > last {
            return None;
        }
        let start = self.line_start_char(first);
        let end = if last.saturating_add(1) < self.raw_line_count() {
            self.line_start_char(last.saturating_add(1))
        } else {
            self.rope.len_chars()
        };
        Some((start, end))
    }

    pub fn delete_range(
        &mut self,
        start_row: usize,
        start_col: usize,
        end_row: usize,
        end_col: usize,
    ) {
        if start_row >= self.len() {
            return;
        }
        let end_row = end_row.min(self.len().saturating_sub(1));
        let line_width = self.line_len(end_row);
        let crosses_newline = end_col >= line_width && end_row < self.len().saturating_sub(1);
        let start_col = self.snap_col(start_row, start_col);
        let end_col = if end_col >= line_width {
            line_width
        } else {
            self.line_cow(end_row)
                .map_or(end_col, |line| unicode::cluster_end(&line, end_col))
        };
        let start = self.position_to_char(start_row, start_col);
        let end = self
            .position_to_char(end_row, end_col)
            .saturating_add(usize::from(crosses_newline));
        if start < end {
            self.keep_final_newline(end_row);
            self.remove_text(start, end);
            self.touch();
        }
    }

    pub fn delete_chars(&mut self, start: usize, end: usize) {
        if self.readonly {
            return;
        }
        let limit = self.rope.len_chars();
        let start = start.min(limit);
        let end = end.min(limit);
        if start >= end {
            return;
        }
        if end == limit {
            let end_row = self.rope.char_to_line(end.saturating_sub(1));
            self.keep_final_newline(end_row);
        }
        self.remove_text(start, end);
        self.touch();
    }

    pub fn delete_span(
        &mut self,
        start_row: usize,
        start_col: usize,
        end_row: usize,
        end_col: usize,
    ) {
        if start_row >= self.len() {
            return;
        }
        let end_row = end_row.min(self.len().saturating_sub(1));
        let start_col = self.snap_col(start_row, start_col);
        let end_col = self
            .line_cow(end_row)
            .map_or(end_col, |line| unicode::snap_end(&line, end_col));
        let start = self.position_to_char(start_row, start_col);
        let end = self.position_to_char(end_row, end_col);
        if start < end {
            self.keep_final_newline(end_row);
            self.remove_text(start, end);
            self.touch();
        }
    }

    pub fn paste_after(&mut self, row: usize, col: usize, text: &str) -> (usize, usize) {
        let text = line_ending::normalize(text);
        let fragments: Vec<&str> = text.split('\n').collect();
        let position = match fragments.as_slice() {
            [first] => self.paste_single(row, col, first),
            [first, rest @ ..] => self.paste_multiple(row, col, first, rest),
            [] => (row, col),
        };
        if !text.is_empty() {
            self.touch();
        }
        position
    }

    fn paste_single(&mut self, row: usize, col: usize, fragment: &str) -> (usize, usize) {
        self.keep_final_newline(row);
        self.ensure_line_exists(row);
        let target = self.next_grapheme_col(row, col);
        let at = self.position_to_char(row, target);
        self.insert_text(at.min(self.rope.len_chars()), fragment);
        (row, col.saturating_add(char_count(fragment)))
    }

    pub fn paste_before(&mut self, row: usize, col: usize, text: &str) -> (usize, usize) {
        let text = line_ending::normalize(text);
        let fragments: Vec<&str> = text.split('\n').collect();
        let position = match fragments.as_slice() {
            [first] => self.paste_single_before(row, col, first),
            [first, rest @ ..] => self.paste_multiple_before(row, col, first, rest),
            [] => (row, col),
        };
        if !text.is_empty() {
            self.touch();
        }
        position
    }

    fn paste_single_before(&mut self, row: usize, col: usize, fragment: &str) -> (usize, usize) {
        self.keep_final_newline(row);
        self.ensure_line_exists(row);
        let at = self.position_to_char(row, col);
        self.insert_text(at.min(self.rope.len_chars()), fragment);
        (row, col.saturating_add(char_count(fragment)))
    }

    fn paste_multiple_before(
        &mut self,
        row: usize,
        col: usize,
        first: &str,
        rest: &[&str],
    ) -> (usize, usize) {
        self.keep_final_newline(row);
        self.ensure_line_exists(row);
        let width = self.line_len(row);
        let insert_col = col.min(width);
        let at = self.position_to_char(row, insert_col);
        let right = self
            .line(row)
            .map_or(String::new(), |line| slice_from_col(&line, insert_col));
        let last = rest.last().copied().unwrap_or("");
        let mut composed = String::from(first);
        for part in rest {
            composed.push('\n');
            composed.push_str(part);
        }
        composed.push_str(&right);
        let remove_end = at
            .saturating_add(char_count(&right))
            .min(self.rope.len_chars());
        self.remove_text(at.min(remove_end), remove_end);
        self.insert_text(at.min(self.rope.len_chars()), &composed);
        (
            row.saturating_add(rest.len()),
            col.saturating_add(char_count(last)),
        )
    }

    fn paste_multiple(
        &mut self,
        row: usize,
        col: usize,
        first: &str,
        rest: &[&str],
    ) -> (usize, usize) {
        self.keep_final_newline(row);
        self.ensure_line_exists(row);
        let insert_col = self.next_grapheme_col(row, col);
        let at = self.position_to_char(row, insert_col);
        let right = self
            .line(row)
            .map_or(String::new(), |line| slice_from_col(&line, insert_col));
        let last = rest.last().copied().unwrap_or("");
        let mut composed = String::from(first);
        for part in rest {
            composed.push('\n');
            composed.push_str(part);
        }
        composed.push_str(&right);
        let remove_end = at
            .saturating_add(char_count(&right))
            .min(self.rope.len_chars());
        self.remove_text(at.min(remove_end), remove_end);
        self.insert_text(at.min(self.rope.len_chars()), &composed);
        (
            row.saturating_add(rest.len()),
            col.saturating_add(char_count(last)),
        )
    }

    pub fn save(&mut self, force: bool) -> Result<()> {
        if self.internal {
            anyhow::bail!("E382: Cannot write, internal buffer");
        }
        if self.directory {
            anyhow::bail!("E382: Cannot write, directory buffer");
        }
        if self.scratch {
            anyhow::bail!("E382: Cannot write, scratch buffer");
        }
        if self.readonly {
            anyhow::bail!("E45: 'readonly' option is set (add ! to override)");
        }
        let Some(path) = self.path.clone() else {
            anyhow::bail!("E32: No file name");
        };
        let hash = self.write_to(&path, force)?;
        self.source_hash = Some(hash);
        self.history.mark_clean_at(&self.rope, self.line_changes);
        Ok(())
    }

    pub fn write_to(&self, path: &str, force: bool) -> Result<[u8; 32]> {
        if self.internal {
            anyhow::bail!("E382: Cannot write, internal buffer");
        }
        if self.directory {
            anyhow::bail!("E382: Cannot write, directory buffer");
        }
        let mut hasher = Sha256::new();
        write::write(Path::new(path), force, |out| {
            let mut writer = HashingWriter::new(BufWriter::new(out), &mut hasher);
            for chunk in self.rope.chunks() {
                self.line_ending.write(&mut writer, chunk)?;
            }
            if self.needs_final_newline() {
                writer.write_all(self.line_ending.as_bytes())?;
            }
            writer.flush()
        })
        .map_err(anyhow::Error::from)?;
        Ok(hasher.finalize().into())
    }

    pub fn file_bytes(&self) -> usize {
        let content = self
            .rope
            .chunks()
            .map(|chunk| self.line_ending.encoded_len(chunk))
            .fold(0, usize::saturating_add);
        let final_newline = if self.needs_final_newline() {
            self.line_ending.as_bytes().len()
        } else {
            0
        };
        content.saturating_add(final_newline)
    }

    pub fn has_final_newline(&self) -> bool {
        self.rope.len_chars() == 0 || self.ends_with_newline()
    }

    fn needs_final_newline(&self) -> bool {
        self.rope.len_chars() > 0 && !self.ends_with_newline()
    }

    pub fn set_path(&mut self, path: Option<&str>, source_hash: Option<[u8; 32]>) {
        self.path = path.map(str::to_string);
        self.source_hash = source_hash;
        if self.path.is_some() {
            self.scratch = false;
        }
    }

    pub fn byte_count(&self) -> usize {
        self.rope.len_bytes()
    }

    fn position_to_char(&self, row: usize, col: usize) -> usize {
        if self.rope.len_chars() == 0 {
            return 0;
        }
        let row = row.min(self.raw_line_count().saturating_sub(1));
        let start = self.rope.line_to_char(row);
        start.saturating_add(col.min(self.stripped_len(row)))
    }

    fn line_start_char(&self, row: usize) -> usize {
        if self.rope.len_chars() == 0 {
            return 0;
        }
        self.rope
            .line_to_char(row.min(self.raw_line_count().saturating_sub(1)))
    }

    fn line_end_char(&self, row: usize) -> usize {
        if self.rope.len_chars() == 0 {
            return 0;
        }
        let row = row.min(self.raw_line_count().saturating_sub(1));
        self.line_start_char(row)
            .saturating_add(self.stripped_len(row))
    }

    fn stripped_len(&self, row: usize) -> usize {
        if self.rope.len_chars() == 0 {
            return 0;
        }
        if row >= self.raw_line_count() {
            return 0;
        }
        self.line_cow(row).map_or(0, |line| line.chars().count())
    }

    fn raw_line_count(&self) -> usize {
        self.rope.len_lines()
    }

    fn ends_with_newline(&self) -> bool {
        if self.rope.len_chars() == 0 {
            return false;
        }
        self.rope.get_char(self.rope.len_chars().saturating_sub(1)) == Some('\n')
    }

    fn ensure_line_exists(&mut self, row: usize) {
        if self.readonly {
            return;
        }
        while self.raw_line_count() <= row {
            let end = self.rope.len_chars();
            self.insert_text(end, "\n");
        }
    }

    fn insert_text(&mut self, index: usize, text: &str) {
        if self.readonly {
            return;
        }
        self.push_adjustment(line_adjust::insertion(&self.rope, index, text));
        self.record_change(index, index, text);
        self.rope.insert(index, text);
    }

    fn remove_text(&mut self, start: usize, end: usize) {
        if self.readonly {
            return;
        }
        self.push_adjustment(line_adjust::char_removal(&self.rope, start, end));
        self.record_change(start, end, "");
        self.rope.remove(start..end);
    }

    fn remove_row_range(&mut self, first: usize, last: usize) {
        if self.readonly || first >= self.len() {
            return;
        }
        let last = last.min(self.len().saturating_sub(1));
        if first > last {
            return;
        }
        let Some((start, end)) = self.line_span_range(first, last) else {
            return;
        };
        if start < end {
            let start = if end == self.rope.len_chars()
                && first > 0
                && start > 0
                && self.line_len(first - 1) > 0
                && self.rope.get_char(start - 1) == Some('\n')
            {
                start - 1
            } else {
                start
            };
            self.push_adjustment(Some(line_adjust::row_removal(first, last)));
            self.record_change(start, end, "");
            self.rope.remove(start..end);
            self.touch();
        }
    }

    fn rewrite_text(&mut self, start: usize, end: usize, text: &str) {
        if self.readonly {
            return;
        }
        let end = end.max(start);
        self.record_change(start, end, "");
        self.rope.remove(start..end);
        let index = start.min(self.rope.len_chars());
        self.record_change(index, index, text);
        self.rope.insert(index, text);
    }

    fn delete_at_line_start(&mut self, row: usize) -> (usize, usize) {
        if row == 0 {
            return (0, 0);
        }
        let prev = row.saturating_sub(1);
        let prev_width = self.line_len(prev);
        let idx = self.line_start_char(row);
        self.remove_text(idx.saturating_sub(1), idx);
        self.touch();
        (prev, prev_width)
    }

    fn delete_at_line_end(&mut self, row: usize) {
        if row.saturating_add(1) >= self.len() {
            return;
        }
        let end = self.line_end_char(row);
        self.remove_text(end, end.saturating_add(1).min(self.rope.len_chars()));
        self.touch();
    }
}

fn strip_ending(text: &str) -> std::borrow::Cow<'_, str> {
    let stripped = text.strip_suffix('\n').unwrap_or(text);
    let stripped = stripped.strip_suffix('\r').unwrap_or(stripped);
    if stripped.len() == text.len() {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(stripped.to_string())
}

fn strip_owned(mut text: String) -> String {
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    text
}

fn slice_from_col(line: &str, col: usize) -> String {
    line.chars().skip(col).collect()
}

pub fn tab_width(ch: char, screen: usize, tabstop: usize) -> usize {
    if ch != '\t' {
        return 1;
    }
    let tabstop = tabstop.max(1);
    tabstop - screen % tabstop
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{}-{:x}-{:x}", std::process::id(), nanos, counter)
}

struct HashingWriter<'a, W> {
    inner: W,
    hasher: &'a mut Sha256,
}

impl<'a, W> HashingWriter<'a, W> {
    fn new(inner: W, hasher: &'a mut Sha256) -> Self {
        Self { inner, hasher }
    }
}

impl<W: Write> Write for HashingWriter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn char_count(text: &str) -> usize {
    text.chars().count()
}

pub fn indent_width_of(line: &str, tabstop: usize) -> usize {
    let mut width = 0;
    for ch in line.chars() {
        if ch != ' ' && ch != '\t' {
            break;
        }
        width += tab_width(ch, width, tabstop);
    }
    width
}

pub fn first_non_blank(line: &str) -> usize {
    line.chars()
        .enumerate()
        .find(|(_, ch)| !ch.is_whitespace())
        .map_or(0, |(idx, _)| idx)
}

fn start_col_of(line: &str) -> usize {
    line.chars()
        .enumerate()
        .find(|(_, ch)| !ch.is_whitespace())
        .map_or(char_count(line), |(idx, _)| idx)
}

#[cfg(test)]
mod adjust_tests {
    use super::*;

    fn adjust(
        line1: usize,
        line2: usize,
        amount: Option<isize>,
        amount_after: isize,
    ) -> LineAdjust {
        LineAdjust {
            line1,
            line2,
            amount,
            amount_after,
        }
    }

    #[test]
    fn delete_line_records_row_adjustment() {
        let mut buffer = Buffer::from_string("a\nb\nc");
        buffer.delete_line(1);
        assert_eq!(buffer.take_line_adjustments(), vec![adjust(2, 2, None, -1)]);
        assert!(buffer.take_line_adjustments().is_empty());
    }

    #[test]
    fn delete_lines_records_row_adjustment() {
        let mut buffer = Buffer::from_string("a\nb\nc\nd");
        buffer.delete_lines(1, 2);
        assert_eq!(buffer.take_line_adjustments(), vec![adjust(2, 3, None, -2)]);
    }

    #[test]
    fn insert_newline_records_insertion_adjustment() {
        let mut buffer = Buffer::from_string("ab\ncd");
        buffer.insert_newline(0, 1);
        assert_eq!(
            buffer.take_line_adjustments(),
            vec![adjust(2, usize::MAX, Some(1), 0)]
        );
    }

    #[test]
    fn paste_lines_below_records_insertion_adjustment() {
        let mut buffer = Buffer::from_string("a\nb");
        buffer.paste_lines_below(0, &["x".to_string(), "y".to_string()]);
        assert_eq!(
            buffer.take_line_adjustments(),
            vec![adjust(2, usize::MAX, Some(2), 0)]
        );
    }

    #[test]
    fn paste_lines_above_records_insertion_adjustment() {
        let mut buffer = Buffer::from_string("a\nb");
        buffer.paste_lines_above(1, &["x".to_string()]);
        assert_eq!(
            buffer.take_line_adjustments(),
            vec![adjust(2, usize::MAX, Some(1), 0)]
        );
    }

    #[test]
    fn delete_span_across_lines_records_char_adjustment() {
        let mut buffer = Buffer::from_string("ab\ncd\nef");
        buffer.delete_span(0, 1, 1, 1);
        assert_eq!(buffer.take_line_adjustments(), vec![adjust(2, 2, None, -1)]);
    }

    #[test]
    fn char_edits_record_nothing() {
        let mut buffer = Buffer::from_string("ab\ncd");
        buffer.insert_char(0, 1, 'x');
        buffer.delete_range(0, 0, 0, 0);
        buffer.clear_line(1);
        assert!(buffer.take_line_adjustments().is_empty());
    }

    #[test]
    fn replace_lines_records_nothing() {
        let mut buffer = Buffer::from_string("  a\n  b\n  c");
        buffer.replace_lines(0, 2, "    a\n    b\n    c");
        assert!(buffer.take_line_adjustments().is_empty());
    }

    #[test]
    fn undo_without_line_changes_records_nothing() {
        let mut buffer = Buffer::from_string("a\nb");
        buffer.checkpoint(0, 0);
        buffer.delete_range(1, 0, 1, 0);
        buffer.take_line_adjustments();
        buffer.undo(0, 0);
        assert!(buffer.take_line_adjustments().is_empty());
    }

    #[test]
    fn undo_records_adjustment() {
        let mut buffer = Buffer::from_string("a\nb\nc");
        buffer.checkpoint(0, 0);
        buffer.delete_line(1);
        buffer.take_line_adjustments();
        buffer.undo(0, 0);
        assert_eq!(buffer.take_line_adjustments(), vec![adjust(2, 1, None, 1)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_string_splits_lines() {
        let b = Buffer::from_string("a\nb");
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(0).as_deref(), Some("a"));
    }

    #[test]
    fn empty_has_one_line() {
        let b = Buffer::from_string("");
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some(""));
    }

    #[test]
    fn trailing_newline_not_counted() {
        let b = Buffer::from_string("ab\ncd\n");
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some("cd"));
    }

    #[test]
    fn trailing_newline_is_not_cursorable_or_visible() {
        let b = Buffer::from_string("hello\n");
        assert_eq!(b.len(), 1);
        assert_eq!(b.max_cursor_row(), 0);
        assert_eq!(b.line(1), None);
        assert_eq!(b.window_lines(0, 3), vec!["hello".to_string()]);
    }

    #[test]
    fn text_lines_returns_logical_lines_without_endings() {
        assert_eq!(
            Buffer::from_string("a\nb\n").text_lines(),
            vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(
            Buffer::from_string("a\r\nb").text_lines(),
            vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(Buffer::from_string("").text_lines(), vec![String::new()]);
    }

    #[test]
    fn max_cursor_row_stops_at_last_line() {
        assert_eq!(Buffer::from_string("a\nb\n").max_cursor_row(), 1);
        assert_eq!(Buffer::from_string("a\nb").max_cursor_row(), 1);
        assert_eq!(Buffer::from_string("").max_cursor_row(), 0);
    }

    #[test]
    fn insert_newline_on_last_line_materializes_empty_line() {
        let mut b = Buffer::from_string("hello\n");
        b.insert_newline(0, 5);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some(""));
        let mut b = Buffer::from_string("hello");
        b.insert_newline(0, 5);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some(""));
        let mut b = Buffer::from_string("");
        b.insert_newline(0, 0);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some(""));
    }

    #[test]
    fn delete_range_emptying_last_line_keeps_it() {
        let mut b = Buffer::from_string("ab\ncd");
        b.delete_range(1, 0, 1, 1);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some(""));
    }

    #[test]
    fn delete_range_one_past_last_line_keeps_it() {
        let mut b = Buffer::from_string("ab\ncd");
        b.delete_range(1, 0, 1, 2);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some(""));
    }

    #[test]
    fn delete_range_on_single_line_leaves_empty_line() {
        let mut b = Buffer::from_string("ab");
        b.delete_range(0, 0, 0, 1);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some(""));
    }

    #[test]
    fn delete_backward_at_line_end_removes_char() {
        let mut b = Buffer::from_string("a\n");
        let (row, col) = b.delete_backward(0, 1);
        assert_eq!((row, col), (0, 0));
        assert_eq!(b.line(0).as_deref(), Some(""));
    }

    #[test]
    fn paste_lines_below_empty_buffer_keeps_blank_first_line() {
        let mut b = Buffer::from_string("");
        b.paste_lines_below(0, &["x".to_string()]);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(0).as_deref(), Some(""));
        assert_eq!(b.line(1).as_deref(), Some("x"));
    }

    #[test]
    fn insert_char_places_char() {
        let mut b = Buffer::from_string("ac");
        b.insert_char(0, 1, 'b');
        assert_eq!(b.line(0).as_deref(), Some("abc"));
    }

    #[test]
    fn insert_newline_splits_line() {
        let mut b = Buffer::from_string("ab");
        b.insert_newline(0, 1);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(0).as_deref(), Some("a"));
        assert_eq!(b.line(1).as_deref(), Some("b"));
    }

    #[test]
    fn delete_backward_removes_char() {
        let mut b = Buffer::from_string("ab");
        let pos = b.delete_backward(0, 2);
        assert_eq!(b.line(0).as_deref(), Some("a"));
        assert_eq!(pos, (0, 1));
    }

    #[test]
    fn delete_backward_joins_lines() {
        let mut b = Buffer::from_string("a\nb");
        let pos = b.delete_backward(1, 0);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some("ab"));
        assert_eq!(pos, (0, 1));
    }

    #[test]
    fn fresh_buffer_is_clean() {
        let b = Buffer::from_string("a");
        assert!(!b.is_dirty());
    }

    #[test]
    fn edit_marks_dirty() {
        let mut b = Buffer::from_string("a");
        b.checkpoint(0, 0);
        b.insert_char(0, 1, 'b');
        assert!(b.is_dirty());
    }

    #[test]
    fn scratch_buffers_refuse_to_save_until_named() {
        let mut buffer = Buffer::from_string("hi");
        buffer.set_scratch(true);
        assert!(buffer.is_scratch());
        assert!(buffer.save(false).is_err());
        buffer.set_path(Some("/tmp/kawi_scratch_named.txt"), None);
        assert!(!buffer.is_scratch());
    }

    #[test]
    fn save_without_path_errors() {
        let mut b = Buffer::from_string("hi");
        assert!(b.save(false).is_err());
        assert!(!b.is_dirty());
    }

    #[test]
    fn write_to_ends_file_with_single_newline() {
        let path = std::env::temp_dir().join("kawi_write_to_final_newline.txt");
        let path_str = path.to_string_lossy().to_string();
        Buffer::from_string("aa\nbb")
            .write_to(&path_str, false)
            .expect("write temp file");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read temp file"),
            "aa\nbb\n"
        );
        Buffer::from_string("aa\nbb\n")
            .write_to(&path_str, false)
            .expect("rewrite temp file");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read temp file"),
            "aa\nbb\n"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_hashes_the_exact_disk_bytes() {
        let dir = std::env::temp_dir().join(format!("kawi_hash_{}_{}", std::process::id(), "save"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        let mut buffer = Buffer::from_string("\u{feff}a\r\n");
        buffer.path = Some(path.to_string_lossy().into_owned());
        buffer.save(false).expect("save");
        let bytes = std::fs::read(&path).expect("disk");
        assert_eq!(buffer.source_hash(), Some(Sha256::digest(&bytes).into()));
        let opened = Buffer::from_file(path.to_str().unwrap()).expect("open");
        assert_eq!(opened.source_hash(), Some(Sha256::digest(&bytes).into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn open_rejects_non_utf8_content() {
        let path = std::env::temp_dir().join(format!(
            "kawi_non_utf8_{}_{}.txt",
            std::process::id(),
            "content"
        ));
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(Buffer::open(path.to_str().unwrap()).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn byte_count_matches_file_bytes() {
        let b = Buffer::from_string("aa\nbb");
        assert_eq!(b.byte_count(), 5);
    }

    #[test]
    fn byte_count_includes_trailing_newline() {
        let b = Buffer::from_string("aa\nbb\n");
        assert_eq!(b.byte_count(), 6);
    }

    #[test]
    fn save_clears_dirty() {
        let path = std::env::temp_dir().join("kawi_dirty_test.txt");
        let path_str = path.to_string_lossy().to_string();
        let mut b = Buffer::from_string("hi");
        b.path = Some(path_str);
        b.checkpoint(0, 0);
        b.insert_char(0, 2, '!');
        assert!(b.is_dirty());
        b.save(false).expect("save temp file");
        assert!(!b.is_dirty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn undo_restores_lines() {
        let mut b = Buffer::from_string("ab");
        b.checkpoint(0, 0);
        b.insert_char(0, 2, 'c');
        assert!(b.undo(0, 0).is_some());
        assert_eq!(b.line(0).as_deref(), Some("ab"));
    }

    #[test]
    fn redo_restores_forward() {
        let mut b = Buffer::from_string("ab");
        b.checkpoint(0, 0);
        b.insert_char(0, 2, 'c');
        b.undo(0, 0);
        assert!(b.redo(0, 0).is_some());
        assert_eq!(b.line(0).as_deref(), Some("abc"));
    }

    #[test]
    fn undo_without_history_returns_false() {
        let mut b = Buffer::from_string("ab");
        assert_eq!(b.undo(0, 0), None);
        assert_eq!(b.redo(0, 0), None);
    }

    #[test]
    fn delete_forward_removes_char() {
        let mut b = Buffer::from_string("ab");
        b.checkpoint(0, 0);
        b.delete_forward(0, 0);
        assert_eq!(b.line(0).as_deref(), Some("b"));
        assert!(b.is_dirty());
    }

    #[test]
    fn delete_forward_joins_lines() {
        let mut b = Buffer::from_string("a\nb");
        b.delete_forward(0, 1);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some("ab"));
    }

    #[test]
    fn delete_line_removes_row() {
        let mut b = Buffer::from_string("a\nb\nc");
        b.checkpoint(0, 0);
        b.delete_line(1);
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(1).as_deref(), Some("c"));
        assert!(b.is_dirty());
    }

    #[test]
    fn delete_last_line_keeps_one_empty() {
        let mut b = Buffer::from_string("a");
        b.delete_line(0);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some(""));
    }

    #[test]
    fn delete_forward_removes_char_unicode() {
        let mut b = Buffer::from_string("aé");
        b.delete_forward(0, 0);
        assert_eq!(b.line(0).as_deref(), Some("é"));
    }

    #[test]
    fn range_text_reads_single_line() {
        let b = Buffer::from_string("abcdef");
        assert_eq!(b.range_text(0, 1, 0, 3), "bcd");
    }

    #[test]
    fn range_text_joins_multiple_lines() {
        let b = Buffer::from_string("ab\ncd\nef");
        assert_eq!(b.range_text(0, 1, 2, 1), "b\ncd\nef");
    }

    #[test]
    fn delete_range_removes_single_line() {
        let mut b = Buffer::from_string("abcdef");
        b.delete_range(0, 1, 0, 3);
        assert_eq!(b.line(0).as_deref(), Some("aef"));
    }

    #[test]
    fn delete_chars_uses_exclusive_offsets() {
        let mut b = Buffer::from_string("abcdef");
        b.delete_chars(1, 3);
        assert_eq!(b.line(0).as_deref(), Some("adef"));
    }

    #[test]
    fn delete_chars_clamps_offsets() {
        let mut b = Buffer::from_string("abcdef");
        b.delete_chars(4, 99);
        assert_eq!(b.line(0).as_deref(), Some("abcd"));
    }

    #[test]
    fn delete_chars_crosses_lines() {
        let mut b = Buffer::from_string("ab\ncd");
        b.delete_chars(1, 4);
        assert_eq!(b.line(0).as_deref(), Some("ad"));
    }

    #[test]
    fn delete_range_joins_remainders() {
        let mut b = Buffer::from_string("ab\ncd\nef");
        b.delete_range(0, 1, 2, 1);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some("a"));
    }

    #[test]
    fn paste_after_inserts_single_line() {
        let mut b = Buffer::from_string("aef");
        assert_eq!(b.paste_after(0, 1, "bcd"), (0, 4));
        assert_eq!(b.line(0).as_deref(), Some("aebcdf"));
    }

    #[test]
    fn paste_before_inserts_at_position() {
        let mut b = Buffer::from_string("def");
        assert_eq!(b.paste_before(0, 0, "abc"), (0, 3));
        assert_eq!(b.line(0).as_deref(), Some("abcdef"));
    }

    #[test]
    fn indent_width_counts_tabs() {
        let b = Buffer::from_string("  x\n\ty\n  \tz");
        assert_eq!(b.indent_width(0, 8), 2);
        assert_eq!(b.indent_width(1, 8), 8);
        assert_eq!(b.indent_width(2, 8), 8);
    }

    #[test]
    fn indent_end_counts_chars() {
        let b = Buffer::from_string("  \tx");
        assert_eq!(b.indent_end(0), 3);
    }

    #[test]
    fn screen_col_expands_tabs() {
        let b = Buffer::from_string("\tfoo");
        assert_eq!(b.screen_col(0, 0, 8), 0);
        assert_eq!(b.screen_col(0, 1, 8), 8);
        assert_eq!(b.screen_col(0, 2, 8), 9);
    }

    #[test]
    fn line_screen_width_measures_the_rendered_line() {
        let b = Buffer::from_string("a\tb\n漢\n");
        assert_eq!(b.line_screen_width(0, 8), 9);
        assert_eq!(b.line_screen_width(1, 8), 2);
        assert_eq!(b.line_screen_width(2, 8), 0);
    }

    #[test]
    fn char_at_returns_char_by_column() {
        let b = Buffer::from_string("a\tb\ncd");
        assert_eq!(b.char_at(0, 0), Some('a'));
        assert_eq!(b.char_at(0, 1), Some('\t'));
        assert_eq!(b.char_at(0, 2), Some('b'));
        assert_eq!(b.char_at(0, 3), None);
        assert_eq!(b.char_at(1, 1), Some('d'));
        assert_eq!(b.char_at(2, 0), None);
    }

    #[test]
    fn char_col_snaps_tab_interior() {
        let b = Buffer::from_string("\tfoo");
        assert_eq!(b.char_col(0, 0, 8), 0);
        assert_eq!(b.char_col(0, 1, 8), 0);
        assert_eq!(b.char_col(0, 8, 8), 1);
        assert_eq!(b.char_col(0, 99, 8), 3);
    }

    #[test]
    fn paste_before_splits_multiple_lines() {
        let mut b = Buffer::from_string("12");
        assert_eq!(b.paste_before(0, 1, "ab\nc"), (1, 2));
        assert_eq!(b.line(0).as_deref(), Some("1ab"));
        assert_eq!(b.line(1).as_deref(), Some("c2"));
    }

    #[test]
    fn shift_case_range_toggles_single_line() {
        let mut b = Buffer::from_string("aBcDeF");
        b.shift_case_range(0, 1, 0, 3, |ch| {
            if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch.to_ascii_lowercase()
            }
        });
        assert_eq!(b.line(0).as_deref(), Some("abCdeF"));
    }

    #[test]
    fn shift_case_range_spans_lines() {
        let mut b = Buffer::from_string("aBcDeF\ngHiJkL");
        b.shift_case_range(0, 1, 1, 1, |ch| ch.to_ascii_lowercase());
        assert_eq!(b.line(0).as_deref(), Some("abcdef"));
        assert_eq!(b.line(1).as_deref(), Some("ghiJkL"));
    }

    #[test]
    fn paste_after_splits_multiple_lines() {
        let mut b = Buffer::from_string("12");
        assert_eq!(b.paste_after(0, 0, "ab\nc"), (1, 1));
        assert_eq!(b.len(), 2);
        assert_eq!(b.line(0).as_deref(), Some("1ab"));
        assert_eq!(b.line(1).as_deref(), Some("c2"));
    }

    #[test]
    fn paste_empty_changes_nothing() {
        let mut b = Buffer::from_string("ab");
        assert_eq!(b.paste_after(0, 0, ""), (0, 0));
        assert_eq!(b.line(0).as_deref(), Some("ab"));
    }

    #[test]
    fn paste_after_journals_its_edit_under_the_new_revision() {
        let mut b = Buffer::from_string("ab\n");
        let revision = b.revision();
        b.paste_after(0, 0, "x");
        assert_eq!(b.revision(), revision.wrapping_add(1));
        assert_eq!(
            b.text_edits_since(revision).expect("edits"),
            vec![TextEdit {
                start: 1,
                end: 1,
                text: "x".to_string(),
            }]
        );
    }

    #[test]
    fn paste_before_journals_its_edit_under_the_new_revision() {
        let mut b = Buffer::from_string("ab\n");
        let revision = b.revision();
        b.paste_before(0, 1, "x");
        assert_eq!(b.revision(), revision.wrapping_add(1));
        assert_eq!(
            b.text_edits_since(revision).expect("edits"),
            vec![TextEdit {
                start: 1,
                end: 1,
                text: "x".to_string(),
            }]
        );
    }

    #[test]
    fn empty_paste_keeps_the_revision() {
        let mut b = Buffer::from_string("ab\n");
        let revision = b.revision();
        b.paste_after(0, 0, "");
        assert_eq!(b.revision(), revision);
    }

    #[test]
    fn span_text_excludes_end() {
        let b = Buffer::from_string("foo bar");
        assert_eq!(b.span_text(0, 0, 0, 4), "foo ");
    }

    #[test]
    fn span_text_joins_newlines() {
        let b = Buffer::from_string("ab\ncd");
        assert_eq!(b.span_text(0, 1, 1, 0), "b\n");
    }

    #[test]
    fn delete_span_keeps_end_char() {
        let mut b = Buffer::from_string("foo bar");
        b.delete_span(0, 0, 0, 4);
        assert_eq!(b.line(0).as_deref(), Some("bar"));
    }

    #[test]
    fn delete_span_joins_lines() {
        let mut b = Buffer::from_string("foo\nbar");
        b.delete_span(0, 0, 1, 0);
        assert_eq!(b.len(), 1);
        assert_eq!(b.line(0).as_deref(), Some("bar"));
    }

    #[test]
    fn paste_lines_below_inserts() {
        let mut b = Buffer::from_string("aa\nbb\ncc");
        assert_eq!(b.paste_lines_below(1, &["bb".to_string()]), 2);
        assert_eq!(b.len(), 4);
        assert_eq!(b.line(2).as_deref(), Some("bb"));
    }

    #[test]
    fn paste_lines_above_inserts() {
        let mut b = Buffer::from_string("aa\nbb\ncc");
        assert_eq!(b.paste_lines_above(1, &["bb".to_string()]), 1);
        assert_eq!(b.len(), 4);
        assert_eq!(b.line(1).as_deref(), Some("bb"));
        assert_eq!(b.line(2).as_deref(), Some("bb"));
    }

    #[test]
    fn paste_lines_above_empty_buffer_inserts() {
        let mut b = Buffer::from_string("");
        assert_eq!(b.paste_lines_above(0, &[String::new()]), 0);
        assert_eq!(b.window_lines(0, 3), vec![String::new(), String::new()]);
    }

    #[test]
    fn clear_line_empties() {
        let mut b = Buffer::from_string("abcdef");
        b.clear_line(0);
        assert_eq!(b.line(0).as_deref(), Some(""));
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn first_non_blank_skips_space() {
        assert_eq!(first_non_blank("  ind"), 2);
        assert_eq!(first_non_blank("ab"), 0);
        assert_eq!(first_non_blank(""), 0);
    }

    #[test]
    fn insert_start_col_prefers_content() {
        let b = Buffer::from_string("  abc\n   \nxyz");
        assert_eq!(b.insert_start_col(0), 2);
        assert_eq!(b.insert_start_col(1), 3);
        assert_eq!(b.insert_start_col(2), 0);
    }

    #[test]
    fn char_index_roundtrips_positions() {
        let b = Buffer::from_string("ab\ncd");
        assert_eq!(b.total_chars(), 5);
        assert_eq!(b.char_index_of(0, 0), 0);
        assert_eq!(b.char_index_of(0, 2), 2);
        assert_eq!(b.char_index_of(1, 1), 4);
        assert_eq!(b.position_of_char(0), (0, 0));
        assert_eq!(b.position_of_char(4), (1, 1));
        assert_eq!(b.position_of_char(5), (1, 2));
        assert_eq!(b.position_of_char(99), (1, 2));
    }

    #[test]
    fn position_of_char_handles_empty() {
        let b = Buffer::from_string("");
        assert_eq!(b.total_chars(), 0);
        assert_eq!(b.position_of_char(0), (0, 0));
    }

    #[test]
    fn position_of_char_handles_trailing_newline() {
        let b = Buffer::from_string("ab\ncd\n");
        assert_eq!(b.position_of_char(b.total_chars()), (2, 0));
        assert_eq!(b.position_of_char(0), (0, 0));
    }

    #[test]
    fn snapshot_is_isolated_from_later_edits() {
        let mut b = Buffer::from_string("ab");
        let snapshot = b.snapshot();
        b.insert_char(0, 2, 'c');
        assert_eq!(snapshot.to_string(), "ab");
        assert_eq!(b.line_text(0), "abc");
    }

    #[test]
    fn readonly_buffers_reject_edits_and_undo() {
        let mut buffer = Buffer::from_string("one\ntwo\n");
        buffer.checkpoint(0, 0);
        buffer.set_readonly(true);
        let revision = buffer.revision();
        buffer.insert_char(0, 0, 'x');
        buffer.delete_backward(1, 0);
        buffer.delete_forward(0, 0);
        buffer.replace_all("other");
        buffer.replace_rope(Rope::from_str("other"));
        buffer.paste_after(0, 0, "tail");
        assert!(buffer.undo(0, 0).is_none());
        assert!(!buffer.redo_keep_cursor(0, 0));
        assert_eq!(buffer.snapshot().to_string(), "one\ntwo\n");
        assert_eq!(buffer.revision(), revision);
    }

    #[test]
    fn replace_rope_swaps_text_and_updates_the_revision() {
        let mut buffer = Buffer::from_string("old");
        let revision = buffer.revision();
        buffer.replace_rope(Rope::from_str("new\ntext"));
        assert_eq!(buffer.line_text(0), "new");
        assert_eq!(buffer.line_text(1), "text");
        assert_ne!(buffer.revision(), revision);
    }

    #[test]
    fn internal_buffers_replace_text_and_reject_writes() {
        let mut buffer = Buffer::from_string("old");
        buffer.path = Some("help:index".to_string());
        buffer.set_readonly(true);
        buffer.set_internal(true);
        assert!(buffer.replace_internal_text("help:topic", "new"));
        assert_eq!(buffer.line_text(0), "new");
        assert_eq!(buffer.path.as_deref(), Some("help:topic"));
        assert!(buffer.save(false).is_err());
        assert!(buffer.write_to("/tmp/kawi_internal_help", false).is_err());
    }

    #[test]
    fn internal_text_replacement_requires_an_internal_buffer() {
        let mut buffer = Buffer::from_string("old");
        assert!(!buffer.replace_internal_text("help:index", "new"));
        assert_eq!(buffer.line_text(0), "old");
    }

    #[test]
    fn readonly_buffers_can_be_made_writable() {
        let mut buffer = Buffer::from_string("one\n");
        buffer.set_readonly(true);
        buffer.set_readonly(false);
        buffer.insert_char(0, 3, '!');
        assert_eq!(buffer.line_text(0), "one!");
    }

    #[test]
    fn buffers_have_stable_distinct_ids() {
        let first = Buffer::from_string("ab");
        let second = Buffer::from_string("cd");
        assert_ne!(first.id(), second.id());
        assert_eq!(first.id(), first.id());
    }

    #[test]
    fn ids_can_be_restored() {
        let mut buffer = Buffer::from_string("ab");
        buffer.set_id("custom".to_string());
        assert_eq!(buffer.id(), "custom");
        assert_eq!(buffer.revision(), 0);
    }

    #[test]
    fn revision_starts_at_zero() {
        let b = Buffer::from_string("ab");
        assert_eq!(b.revision(), 0);
    }

    #[test]
    fn revision_bumps_on_edit() {
        let mut b = Buffer::from_string("ab");
        b.insert_char(0, 2, 'c');
        assert_eq!(b.revision(), 1);
        b.delete_backward(0, 3);
        assert_eq!(b.revision(), 2);
    }

    #[test]
    fn revision_holds_without_edit() {
        let mut b = Buffer::from_string("ab");
        let _ = b.line(0);
        let _ = b.position_of_char(1);
        assert_eq!(b.revision(), 0);
        b.checkpoint(0, 0);
        assert_eq!(b.revision(), 0);
    }

    #[test]
    fn revision_bumps_on_undo_restoring() {
        let mut b = Buffer::from_string("ab");
        b.checkpoint(0, 0);
        b.insert_char(0, 2, 'c');
        let before = b.revision();
        assert!(b.undo(0, 0).is_some());
        assert_eq!(b.revision(), before.saturating_add(1));
        assert!(b.redo(0, 0).is_some());
        assert_eq!(b.revision(), before.saturating_add(2));
    }

    #[test]
    fn text_edits_describe_insertions() {
        let mut b = Buffer::from_string("ac");
        b.insert_char(0, 1, 'b');
        let edits = b.text_edits_since(0).expect("edits");
        assert_eq!(
            edits,
            vec![TextEdit {
                start: 1,
                end: 1,
                text: "b".to_string(),
            }]
        );
    }

    #[test]
    fn text_edits_join_every_revision_since_the_base() {
        let mut b = Buffer::from_string("a");
        b.insert_char(0, 1, 'b');
        b.insert_char(0, 2, 'c');
        let edits = b.text_edits_since(0).expect("edits");
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].start, 1);
        assert_eq!(edits[1].start, 2);
        assert!(b.text_edits_since(1).expect("edits").len() == 1);
        assert!(b.text_edits_since(2).expect("edits").is_empty());
    }

    #[test]
    fn text_edits_cover_replacements_and_deletions() {
        let mut b = Buffer::from_string("one two");
        b.replace_all("three");
        let edits = b.text_edits_since(0).expect("edits");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].text, "three");
        b.delete_span(0, 0, 0, 5);
        let edits = b.text_edits_since(1).expect("edits");
        let before = Rope::from_str("three");
        let after = crate::text_edit::apply_text_edits(&before, &edits).expect("edits apply");
        assert_eq!(after.to_string(), b.snapshot().to_string());
    }

    #[test]
    fn text_edit_batch_updates_rope_and_journals_one_change() {
        let mut b = Buffer::from_string("one two three");
        let edits = vec![
            TextEdit {
                start: 8,
                end: 13,
                text: String::new(),
            },
            TextEdit {
                start: 4,
                end: 7,
                text: "2".to_string(),
            },
        ];
        b.apply_text_edits(&edits).expect("edits");
        assert_eq!(b.snapshot().to_string(), "one 2 ");
        let journal = b.text_edits_since(0).expect("edits");
        assert_eq!(
            journal,
            vec![TextEdit {
                start: 4,
                end: 13,
                text: "2 ".to_string(),
            }]
        );
        assert_eq!(b.take_changes().len(), 1);
    }

    #[test]
    fn rejected_text_edits_leave_the_buffer_unchanged() {
        let mut b = Buffer::from_string("alpha");
        let edits = vec![
            TextEdit {
                start: 0,
                end: 3,
                text: "x".to_string(),
            },
            TextEdit {
                start: 2,
                end: 4,
                text: "y".to_string(),
            },
        ];
        assert_eq!(b.apply_text_edits(&edits), Err(TextEditError::Overlapping));
        assert_eq!(b.snapshot().to_string(), "alpha");
        assert_eq!(b.revision(), 0);
    }

    #[test]
    fn text_edits_describe_undo() {
        let mut b = Buffer::from_string("ab");
        b.checkpoint(0, 0);
        b.insert_char(0, 2, 'c');
        assert!(b.undo(0, 0).is_some());
        let edits = b.text_edits_since(1).expect("edits");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].start, 2);
        assert_eq!(edits[0].end, 3);
        assert_eq!(edits[0].text, "");
    }

    #[test]
    fn text_edits_describe_internal_replacements() {
        let mut b = Buffer::from_string("old");
        b.set_internal(true);
        assert!(b.replace_internal_text("help:index", "new"));
        let edits = b.text_edits_since(0).expect("edits");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].text, "new");
    }

    #[test]
    fn text_edits_reject_revisions_outside_the_history() {
        let mut b = Buffer::from_string("");
        assert!(b.text_edits_since(0).is_some());
        assert!(b.text_edits_since(1).is_none());
        b.insert_char(0, 0, 'a');
        assert!(b.text_edits_since(0).is_some());
        assert!(b.text_edits_since(2).is_none());
    }

    #[test]
    fn text_edit_history_drops_old_revisions() {
        let mut b = Buffer::from_string("");
        for _ in 0..=EDIT_HISTORY_REVISIONS {
            b.insert_char(0, 0, 'a');
        }
        assert!(b.text_edits_since(0).is_none());
        assert!(b.text_edits_since(b.revision()).is_some());
    }
}
