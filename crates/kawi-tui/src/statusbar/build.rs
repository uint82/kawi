use super::segment::{
    Section, Segment, SegmentId, SegmentStyle, StatusBarConfig, BADGE_PADDING, REQUIRED_PRIORITY,
};
use super::{GitStatusInfo, PluginSegment, StatusInfo};

const SEPARATOR: &str = "\u{2502}";
// Line right aligned in three, column left aligned in two: the column's spare
// cell absorbs a second digit before the field has to grow.
const POSITION_LINE_WIDTH: usize = 3;
const POSITION_COLUMN_WIDTH: usize = 2;
const FILE_PRIORITY: u8 = 200;
const SELECTION_PRIORITY: u8 = 190;
const MACRO_PRIORITY: u8 = 185;
const MODIFIED_PRIORITY: u8 = 180;
const READONLY_PRIORITY: u8 = 175;
const DIAGNOSTICS_PRIORITY: u8 = 170;
const WORKSPACE_DIAGNOSTICS_PRIORITY: u8 = 165;
const GIT_PRIORITY: u8 = 160;
const SEARCH_COUNT_PRIORITY: u8 = 158;
const LSP_PRIORITY: u8 = 150;
const DEBUG_PRIORITY: u8 = 148;
const PLUGIN_PRIORITY: u8 = 155;
const SEPARATOR_PRIORITY: u8 = DIAGNOSTICS_PRIORITY.saturating_sub(1);
const PERCENT_PRIORITY: u8 = 140;
const FILETYPE_PRIORITY: u8 = 130;
const INDENT_PRIORITY: u8 = 120;
const ENCODING_PRIORITY: u8 = 110;
const FILE_SIZE_PRIORITY: u8 = 105;
const EOL_PRIORITY: u8 = 100;
const FILE_MIN_WIDTH: usize = 12;

struct SegmentSpec {
    style: SegmentStyle,
    priority: u8,
    flex: bool,
    min_width: usize,
}

pub fn build_segments(
    info: &StatusInfo<'_>,
    active: bool,
    config: &StatusBarConfig,
) -> Vec<Segment> {
    let mut segments = Vec::new();
    push_section(
        &mut segments,
        info,
        active,
        config,
        Section::Left,
        &config.left,
    );
    push_section(
        &mut segments,
        info,
        active,
        config,
        Section::Center,
        &config.center,
    );
    push_section(
        &mut segments,
        info,
        active,
        config,
        Section::Right,
        &config.right,
    );
    segments
}

fn push_section(
    segments: &mut Vec<Segment>,
    info: &StatusInfo<'_>,
    active: bool,
    config: &StatusBarConfig,
    section: Section,
    ids: &[SegmentId],
) {
    for id in ids {
        if *id == SegmentId::Plugins {
            push_plugin_segments(segments, info.plugins, active, section);
            continue;
        }
        if *id == SegmentId::Diagnostics {
            push_diagnostic_segments(segments, info, active, config, section);
            continue;
        }
        if !active && !matches!(id, SegmentId::File | SegmentId::Modified) {
            continue;
        }
        let Some(text) = segment_text(info, *id, active, config) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let spec = segment_spec(*id, info, config);
        let padding = if spec.style.is_badge() {
            BADGE_PADDING
        } else {
            0
        };
        segments.push(Segment {
            id: *id,
            icon: if *id == SegmentId::File {
                info.icon
            } else {
                None
            },
            text,
            style: spec.style,
            priority: spec.priority,
            section,
            flex: spec.flex,
            min_width: spec.min_width,
            padding,
        });
    }
}

fn push_plugin_segments(
    segments: &mut Vec<Segment>,
    plugins: &[PluginSegment],
    active: bool,
    section: Section,
) {
    if !active {
        return;
    }
    for plugin in plugins {
        if plugin.text.is_empty() {
            continue;
        }
        segments.push(Segment {
            id: SegmentId::Plugins,
            icon: None,
            text: plugin.text.clone(),
            style: SegmentStyle::Plugin(plugin.style),
            priority: PLUGIN_PRIORITY,
            section,
            flex: false,
            min_width: 0,
            padding: BADGE_PADDING,
        });
    }
}

fn push_diagnostic_segments(
    segments: &mut Vec<Segment>,
    info: &StatusInfo<'_>,
    active: bool,
    config: &StatusBarConfig,
    section: Section,
) {
    if !active || info.diagnostics.is_empty() {
        return;
    }
    push_separator(segments, section);
    for count in info.diagnostics {
        let style = if config.color_modes {
            SegmentStyle::DiagnosticText(count.severity)
        } else {
            SegmentStyle::Default
        };
        segments.push(Segment {
            id: SegmentId::Diagnostics,
            icon: None,
            text: count.text.clone(),
            style,
            priority: DIAGNOSTICS_PRIORITY,
            section,
            flex: false,
            min_width: 0,
            padding: 0,
        });
    }
    push_separator(segments, section);
}

// Separators are their own segments so they stay neutral instead of
// inheriting the severity color of whichever count they touch. Their lower
// priority makes them the first to go when the line gets tight, which beats
// leaving a pipe guarding nothing.
fn push_separator(segments: &mut Vec<Segment>, section: Section) {
    segments.push(Segment {
        id: SegmentId::Separators,
        icon: None,
        text: SEPARATOR.to_string(),
        style: SegmentStyle::Default,
        priority: SEPARATOR_PRIORITY,
        section,
        flex: false,
        min_width: 0,
        padding: 0,
    });
}

fn segment_text(
    info: &StatusInfo<'_>,
    id: SegmentId,
    active: bool,
    config: &StatusBarConfig,
) -> Option<String> {
    match id {
        SegmentId::Mode => active.then(|| mode_text(info, config)),
        SegmentId::File => Some(file_text(info)),
        SegmentId::Modified => info.dirty.then(|| "[+]".to_string()),
        SegmentId::ReadOnly => info.readonly.then(|| "[readonly]".to_string()),
        SegmentId::Diagnostics => None,
        SegmentId::WorkspaceDiagnostics => info.workspace_diagnostics.map(str::to_string),
        SegmentId::Git => info.git.as_ref().map(git_text),
        SegmentId::Lsp => info.lsp.map(str::to_string),
        SegmentId::Debug => info.debug.map(str::to_string),
        SegmentId::Selection => info.selection.map(str::to_string),
        SegmentId::SearchCount => info.search_count.map(str::to_string),
        SegmentId::Macro => info
            .macro_recording
            .map(|register| format!("recording @{register}")),
        SegmentId::FileType => filetype_text(info),
        SegmentId::FileSize => info.file_size.and_then(filesize_text),
        SegmentId::Indent => info.indent.map(str::to_string),
        SegmentId::Encoding => info.encoding.map(str::to_string),
        SegmentId::Eol => info.eol.map(str::to_string),
        SegmentId::Percent => info.percent.map(str::to_string),
        SegmentId::Position => active.then(|| position_text(info)),
        SegmentId::Plugins | SegmentId::Separators => None,
    }
}

fn mode_text(info: &StatusInfo<'_>, config: &StatusBarConfig) -> String {
    config
        .mode_labels
        .get(&info.mode_kind)
        .cloned()
        .unwrap_or_else(|| info.mode.to_string())
}

fn file_text(info: &StatusInfo<'_>) -> String {
    let mut text = info.filename.to_string();
    if let Some(external) = info.external {
        text.push_str(" [");
        text.push_str(external);
        text.push(']');
    }
    text
}

fn git_text(git: &GitStatusInfo<'_>) -> String {
    let mut text = String::new();
    if let Some(operation) = git.operation {
        text.push_str(operation);
        text.push(' ');
    }
    text.push_str(git.branch);
    if git.ahead > 0 {
        text.push_str(&format!(" +{}", git.ahead));
    }
    if git.behind > 0 {
        text.push_str(&format!(" -{}", git.behind));
    }
    text
}

fn position_text(info: &StatusInfo<'_>) -> String {
    let line = if info.empty_buffer {
        0
    } else {
        info.row.saturating_add(1)
    };
    let col = if info.line_empty {
        0
    } else {
        info.col.saturating_add(1)
    };
    let virtcol = info.virtcol.saturating_add(1);
    let position = if col == virtcol {
        format!("{line:>POSITION_LINE_WIDTH$}:{col:<POSITION_COLUMN_WIDTH$}")
    } else {
        format!("{line:>POSITION_LINE_WIDTH$}:{col}-{virtcol}")
    };
    // One cell of margin on each side of the block.
    let position = format!("{position} ");
    let text = match info.percent {
        Some(percent) => format!("{percent} {SEPARATOR} {position}"),
        None => position,
    };
    format!(" {text}")
}

fn filetype_text(info: &StatusInfo<'_>) -> Option<String> {
    match (info.encoding, info.filetype) {
        (Some(encoding), Some(filetype)) => Some(format!("{encoding} {SEPARATOR} {filetype}")),
        (Some(encoding), None) => Some(encoding.to_string()),
        (None, Some(filetype)) => Some(filetype.to_string()),
        (None, None) => None,
    }
}

fn filesize_text(bytes: usize) -> Option<String> {
    if bytes == 0 {
        return None;
    }
    const SUFFIXES: [&str; 4] = ["b", "k", "m", "g"];
    let mut size = bytes as f64;
    let mut index = 0;
    while size > 1024.0 && index + 1 < SUFFIXES.len() {
        size /= 1024.0;
        index += 1;
    }
    let suffix = SUFFIXES[index];
    Some(if index == 0 {
        format!("{size:.0}{suffix}")
    } else {
        format!("{size:.1}{suffix}")
    })
}

fn segment_spec(id: SegmentId, info: &StatusInfo<'_>, config: &StatusBarConfig) -> SegmentSpec {
    let style = segment_style(id, info, config);
    let (priority, flex, min_width) = match id {
        SegmentId::Mode | SegmentId::Position => (REQUIRED_PRIORITY, false, 0),
        SegmentId::File => (FILE_PRIORITY, true, FILE_MIN_WIDTH),
        SegmentId::Selection => (SELECTION_PRIORITY, false, 0),
        SegmentId::SearchCount => (SEARCH_COUNT_PRIORITY, false, 0),
        SegmentId::Macro => (MACRO_PRIORITY, false, 0),
        SegmentId::Modified => (MODIFIED_PRIORITY, false, 0),
        SegmentId::ReadOnly => (READONLY_PRIORITY, false, 0),
        SegmentId::Diagnostics => (DIAGNOSTICS_PRIORITY, false, 0),
        SegmentId::WorkspaceDiagnostics => (WORKSPACE_DIAGNOSTICS_PRIORITY, false, 0),
        SegmentId::Git => (GIT_PRIORITY, false, 0),
        SegmentId::Lsp => (LSP_PRIORITY, false, 0),
        SegmentId::Debug => (DEBUG_PRIORITY, false, 0),
        SegmentId::Percent => (PERCENT_PRIORITY, false, 0),
        SegmentId::FileType => (FILETYPE_PRIORITY, false, 0),
        SegmentId::FileSize => (FILE_SIZE_PRIORITY, false, 0),
        SegmentId::Indent => (INDENT_PRIORITY, false, 0),
        SegmentId::Encoding => (ENCODING_PRIORITY, false, 0),
        SegmentId::Eol => (EOL_PRIORITY, false, 0),
        SegmentId::Plugins => (PLUGIN_PRIORITY, false, 0),
        SegmentId::Separators => (SEPARATOR_PRIORITY, false, 0),
    };
    SegmentSpec {
        style,
        priority,
        flex,
        min_width,
    }
}

fn segment_style(id: SegmentId, info: &StatusInfo<'_>, config: &StatusBarConfig) -> SegmentStyle {
    if !config.color_modes {
        return SegmentStyle::Default;
    }
    match id {
        SegmentId::Mode => SegmentStyle::Mode(info.mode_kind),
        SegmentId::Modified => SegmentStyle::Modified,
        SegmentId::ReadOnly => SegmentStyle::ReadOnly,
        SegmentId::Diagnostics => SegmentStyle::Default,
        SegmentId::WorkspaceDiagnostics => info
            .workspace_diagnostics_severity
            .map_or(SegmentStyle::Default, SegmentStyle::Diagnostic),
        SegmentId::Git => SegmentStyle::Git,
        SegmentId::Lsp => SegmentStyle::Lsp,
        SegmentId::Debug => SegmentStyle::Debug,
        SegmentId::Selection => SegmentStyle::Selection,
        SegmentId::Macro => SegmentStyle::Macro,
        SegmentId::FileType => SegmentStyle::FileType,
        SegmentId::Indent => SegmentStyle::Indent,
        SegmentId::Encoding => SegmentStyle::Encoding,
        SegmentId::Eol => SegmentStyle::Eol,
        SegmentId::Percent => SegmentStyle::Percent,
        SegmentId::Position => SegmentStyle::Position(info.mode_kind),
        SegmentId::File
        | SegmentId::FileSize
        | SegmentId::SearchCount
        | SegmentId::Plugins
        | SegmentId::Separators => SegmentStyle::Default,
    }
}
