use kawi_tui::frame::VirtualText;
use kawi_tui::icons::{self, Icon, ICON_CELLS};

use crate::app::diagnostic_ui::VirtualTextRequest;
use crate::app::directory::{DirectoryBuffer, EntryKind, MetadataColumns};
use crate::app::App;

const SYMLINK_ARROW: &str = " -> ";

impl App {
    pub(super) fn directory_prefix_width(&self, number: usize) -> usize {
        let Some(state) = self.directory.get(number) else {
            return 0;
        };
        let metadata = state.metadata_width(self.directory_options.metadata);
        metadata.saturating_add(icon_width(self.icons))
    }

    pub(in crate::app) fn directory_virtual_texts(
        &self,
        number: usize,
        rows: &[usize],
    ) -> Vec<Vec<VirtualText>> {
        let Some(state) = self.directory.get(number) else {
            return empty_virtual_texts(rows.len());
        };
        let width = state.metadata_width(self.directory_options.metadata);
        let columns = self.directory_options.metadata;
        rows.iter()
            .map(|row| {
                let mut texts = Vec::with_capacity(3);
                if self.icons {
                    if let Some(icon) = directory_icon(state, *row) {
                        texts.push(VirtualText::icon(icon));
                    }
                }
                if let Some(text) = metadata_virtual_text(state, *row, columns, width) {
                    texts.push(text);
                }
                if let Some(text) = symlink_virtual_text(state, *row) {
                    texts.push(text);
                }
                texts
            })
            .collect()
    }

    pub(super) fn pane_virtual_texts(
        &self,
        number: usize,
        request: VirtualTextRequest<'_>,
    ) -> Vec<Vec<VirtualText>> {
        if self.directory.contains(number) {
            self.directory_virtual_texts(number, request.rows)
        } else {
            self.virtual_texts(request)
                .into_iter()
                .map(|text| text.into_iter().collect())
                .collect()
        }
    }

    pub(in crate::app) fn sync_directory_prefix_width(&mut self) {
        let width = self.directory_prefix_width(self.editor.buffer_number());
        if self.editor.gutter_extra_width() == width {
            return;
        }
        self.editor.set_gutter_extra_width(width);
        self.editor.reveal_cursor_horizontally();
    }
}

fn icon_width(enabled: bool) -> usize {
    if enabled {
        ICON_CELLS
    } else {
        0
    }
}

fn directory_icon(state: &DirectoryBuffer, row: usize) -> Option<Icon> {
    let (kind, name) = state.entry_identity(row)?;
    let name = name.to_string_lossy();
    Some(match kind {
        EntryKind::Directory => icons::for_dir(&name, false),
        EntryKind::Symlink => icons::SYMLINK,
        _ => icons::for_file(&name),
    })
}

fn metadata_virtual_text(
    state: &DirectoryBuffer,
    row: usize,
    columns: MetadataColumns,
    width: usize,
) -> Option<VirtualText> {
    if width == 0 {
        return None;
    }
    let text = state
        .metadata_text(row, columns)
        .unwrap_or_else(|| " ".repeat(width));
    Some(VirtualText::metadata(text))
}

fn symlink_virtual_text(state: &DirectoryBuffer, row: usize) -> Option<VirtualText> {
    let target = state.symlink_target(row)?;
    Some(VirtualText::metadata_suffix(format!(
        "{SYMLINK_ARROW}{target}"
    )))
}

fn empty_virtual_texts(count: usize) -> Vec<Vec<VirtualText>> {
    std::iter::repeat_with(Vec::new).take(count).collect()
}
