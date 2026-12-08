use super::segment::{
    Section, Segment, SegmentId, SegmentStyle, StatusBarConfig, BADGE_PADDING, REQUIRED_PRIORITY,
};
use super::{GitStatusInfo, PluginSegment, StatusInfo};

const FILE_PRIORITY: u8 = 200;
const SELECTION_PRIORITY: u8 = 190;
const MACRO_PRIORITY: u8 = 185;
const MODIFIED_PRIORITY: u8 = 180;
const READONLY_PRIORITY: u8 = 175;
const DIAGNOSTICS_PRIORITY: u8 = 170;
const WORKSPACE_DIAGNOSTICS_PRIORITY: u8 = 165;
const GIT_PRIORITY: u8 = 160;
const LSP_PRIORITY: u8 = 150;
const DEBUG_PRIORITY: u8 = 148;
const PLUGIN_PRIORITY: u8 = 155;
const PERCENT_PRIORITY: u8 = 140;
const FILETYPE_PRIORITY: u8 = 130;
const INDENT_PRIORITY: u8 = 120;
const ENCODING_PRIORITY: u8 = 110;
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
    if !active {
        return;
    }
    let last = info.diagnostics.len().saturating_sub(1);
    for (index, count) in info.diagnostics.iter().enumerate() {
        let style = if config.color_modes {
            SegmentStyle::DiagnosticText(count.severity)
        } else {
            SegmentStyle::Default
        };
        segments.push(Segment {
            id: SegmentId::Diagnostics,
            icon: None,
            text: wrapped_count_text(&count.text, index == 0, index == last),
            style,
            priority: DIAGNOSTICS_PRIORITY,
            section,
            flex: false,
            min_width: 0,
            padding: 0,
        });
    }
}

// The pipes ride on the outermost counts because pruning drops segments from
// the end; a pipe as its own segment could be orphaned from its counts.
fn wrapped_count_text(text: &str, first: bool, last: bool) -> String {
    let mut wrapped = String::with_capacity(text.len().saturating_add(4));
    if first {
        wrapped.push_str("| ");
    }
    wrapped.push_str(text);
    if last {
        wrapped.push_str(" |");
    }
    wrapped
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
        SegmentId::Macro => info
            .macro_recording
            .map(|register| format!("recording @{register}")),
        SegmentId::FileType => filetype_text(info),
        SegmentId::Indent => info.indent.map(str::to_string),
        SegmentId::Encoding => info.encoding.map(str::to_string),
        SegmentId::Eol => info.eol.map(str::to_string),
        SegmentId::Percent => info.percent.map(str::to_string),
        SegmentId::Position => active.then(|| position_text(info)),
        SegmentId::Plugins => None,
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
        format!("{line}:{col}")
    } else {
        format!("{line}:{col}-{virtcol}")
    };
    match info.percent {
        Some(percent) => format!("{percent} | {position}"),
        None => position,
    }
}

fn filetype_text(info: &StatusInfo<'_>) -> Option<String> {
    match (info.encoding, info.filetype) {
        (Some(encoding), Some(filetype)) => Some(format!("{encoding} | {filetype}")),
        (Some(encoding), None) => Some(encoding.to_string()),
        (None, Some(filetype)) => Some(filetype.to_string()),
        (None, None) => None,
    }
}

fn segment_spec(id: SegmentId, info: &StatusInfo<'_>, config: &StatusBarConfig) -> SegmentSpec {
    let style = segment_style(id, info, config);
    let (priority, flex, min_width) = match id {
        SegmentId::Mode | SegmentId::Position => (REQUIRED_PRIORITY, false, 0),
        SegmentId::File => (FILE_PRIORITY, true, FILE_MIN_WIDTH),
        SegmentId::Selection => (SELECTION_PRIORITY, false, 0),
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
        SegmentId::Indent => (INDENT_PRIORITY, false, 0),
        SegmentId::Encoding => (ENCODING_PRIORITY, false, 0),
        SegmentId::Eol => (EOL_PRIORITY, false, 0),
        SegmentId::Plugins => (PLUGIN_PRIORITY, false, 0),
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
        SegmentId::Position => SegmentStyle::Position,
        SegmentId::File | SegmentId::Plugins => SegmentStyle::Default,
    }
}
