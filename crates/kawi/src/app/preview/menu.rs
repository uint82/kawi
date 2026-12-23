use kawi_tui::frame::PickerPreview;

use super::PreviewState;

const PREVIEW_LOADING: &str = "Loading preview...";

pub(crate) fn preview_menu(
    preview: &PreviewState,
    tabstop: usize,
    icons: bool,
) -> Option<PickerPreview<'_>> {
    Some(PickerPreview {
        icon: if icons { preview.icon() } else { None },
        title: preview
            .title()
            .or_else(|| preview.is_loading().then_some(PREVIEW_LOADING))?,
        lines: preview.lines(),
        first_line: preview.first_line(),
        total_lines: preview.total_lines(),
        top_line: preview.top_line(),
        left: preview.left(),
        focus_line: preview.focus_line(),
        syntax_spans: preview.syntax(),
        tabstop,
    })
}
