use super::Rect;
use crate::text::display_width;

pub struct KeyMenu<'a> {
    pub rect: Rect,
    pub title: &'a str,
    pub breadcrumb: &'a str,
    pub hint: Option<&'a str>,
    pub rows: &'a [KeyRow],
    pub columns: &'a [KeyColumn],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    pub key: String,
    pub description: String,
}

impl KeyRow {
    pub fn new(key: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            description: description.into(),
        }
    }

    pub fn key_label(&self) -> &str {
        &self.key
    }

    pub fn key_width(&self) -> usize {
        display_width(&self.key).max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyColumn {
    pub start: usize,
    pub len: usize,
    pub offset: usize,
    pub width: usize,
    pub key_width: usize,
    pub description_offset: usize,
}
