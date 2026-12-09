use super::super::build_segments;
use super::super::layout::layout;
use super::super::segment::{ModeKind, SegmentId, StatusBarConfig};
use super::super::{GitStatusInfo, StatusInfo};
use super::{diagnostics, info};

fn line_texts(status: &StatusInfo<'_>, width: usize, config: &StatusBarConfig) -> Vec<String> {
    let segments = build_segments(status, true, config);
    let line = layout(&segments, width, &config.separator);
    line.spans
        .into_iter()
        .filter(|span| span.id.is_some())
        .map(|span| span.text)
        .collect()
}

fn position_texts(status: &StatusInfo<'_>) -> Vec<String> {
    let config = StatusBarConfig {
        left: Vec::new(),
        right: vec![SegmentId::Position],
        ..StatusBarConfig::default()
    };
    line_texts(status, 80, &config)
}

#[test]
fn default_layout_contains_the_documented_elements() {
    let counts = diagnostics(&[
        ("E1", super::super::DiagnosticSeverity::Error),
        ("W2", super::super::DiagnosticSeverity::Warning),
    ]);
    let mut status = info("src/main.rs");
    status.dirty = true;
    status.diagnostics = &counts;
    status.git = Some(GitStatusInfo {
        branch: "main",
        operation: None,
        ahead: 1,
        behind: 2,
    });
    status.lsp = Some("lsp: rust-analyzer");
    status.filetype = Some("rust");
    status.encoding = Some("utf-8");
    status.indent = Some("4 spaces");
    status.selection = Some("1 char");
    status.percent = Some("42%");
    status.file_size = Some(2048);
    status.search_count = Some("[2/16]");
    let texts = line_texts(&status, 120, &StatusBarConfig::default());
    assert_eq!(
        texts,
        vec![
            "NORMAL",
            "src/main.rs",
            "[+]",
            "\u{2502}",
            "E1",
            "W2",
            "\u{2502}",
            "main +1 -2",
            "lsp: rust-analyzer",
            "2.0k",
            "[2/16]",
            "1 char",
            "utf-8 \u{2502} rust",
            " 42% \u{2502}   1:1  ",
        ]
    );
}

#[test]
fn file_sizes_switch_units_above_1024() {
    for (bytes, expected) in [
        (512, "512b"),
        (1024, "1024b"),
        (1025, "1.0k"),
        (1024 * 1024, "1024.0k"),
    ] {
        let mut status = info("a.txt");
        status.file_size = Some(bytes);
        let segments = build_segments(&status, true, &StatusBarConfig::default());
        let size = segments
            .iter()
            .find(|segment| segment.id == SegmentId::FileSize)
            .expect("file size");
        assert_eq!(size.text, expected);
    }
}

#[test]
fn empty_files_have_no_size_segment() {
    let mut status = info("a.txt");
    status.file_size = Some(0);
    let segments = build_segments(&status, true, &StatusBarConfig::default());
    assert!(!segments
        .iter()
        .any(|segment| segment.id == SegmentId::FileSize));
}

#[test]
fn position_pads_short_numbers_and_keeps_a_trailing_margin() {
    assert_eq!(position_texts(&info("a.txt")), vec!["   1:1  "]);
}

#[test]
fn long_positions_keep_their_full_text() {
    let mut status = info("a.txt");
    status.row = 110;
    status.col = 110;
    status.virtcol = 110;
    assert_eq!(position_texts(&status), vec![" 111:111 "]);
}

#[test]
fn position_style_carries_the_mode() {
    let mut status = info("a.txt");
    status.mode_kind = ModeKind::Insert;
    let config = StatusBarConfig {
        color_modes: true,
        ..StatusBarConfig::default()
    };
    let segments = build_segments(&status, true, &config);
    let position = segments
        .iter()
        .find(|segment| segment.id == SegmentId::Position)
        .expect("position");
    assert_eq!(
        position.style,
        super::super::SegmentStyle::Position(ModeKind::Insert)
    );
}

#[test]
fn two_digit_columns_do_not_widen_the_position() {
    let mut status = info("a.txt");
    status.row = 110;
    let one_digit = position_texts(&status);
    status.col = 9;
    status.virtcol = 9;
    let two_digits = position_texts(&status);
    assert_eq!(
        crate::text::display_width(&one_digit[0]),
        crate::text::display_width(&two_digits[0])
    );
}

#[test]
fn debug_status_is_rendered() {
    let mut status = info("src/main.rs");
    status.debug = Some("dap: stopped");
    let texts = line_texts(&status, 120, &StatusBarConfig::default());
    assert!(texts.contains(&"dap: stopped".to_string()));
}

#[test]
fn visual_and_recording_states_add_transient_elements() {
    let mut status = info("src/main.rs");
    status.mode = "VISUAL";
    status.mode_kind = ModeKind::Visual;
    status.selection = Some("3 lines");
    status.macro_recording = Some('q');
    let config = StatusBarConfig {
        right: vec![
            SegmentId::Selection,
            SegmentId::Macro,
            SegmentId::FileType,
            SegmentId::Encoding,
            SegmentId::Position,
        ],
        ..StatusBarConfig::default()
    };
    let texts = line_texts(&status, 120, &config);
    assert!(texts.contains(&"VISUAL".to_string()));
    assert!(texts.contains(&"3 lines".to_string()));
    assert!(texts.contains(&"recording @q".to_string()));
}

#[test]
fn readonly_files_show_the_readonly_indicator() {
    let mut status = info("src/main.rs");
    status.readonly = true;
    let texts = line_texts(&status, 120, &StatusBarConfig::default());
    assert!(texts.contains(&"[readonly]".to_string()));
}

#[test]
fn inactive_windows_show_only_the_file_and_modified_state() {
    let counts = diagnostics(&[("E1", super::super::DiagnosticSeverity::Error)]);
    let mut status = info("src/main.rs");
    status.dirty = true;
    status.readonly = true;
    status.mode = "INSERT";
    status.mode_kind = ModeKind::Insert;
    status.diagnostics = &counts;
    let segments = build_segments(&status, false, &StatusBarConfig::default());
    let ids: Vec<SegmentId> = segments.iter().map(|segment| segment.id).collect();
    assert_eq!(ids, vec![SegmentId::File, SegmentId::Modified]);
}

#[test]
fn configured_mode_labels_replace_the_keymap_label() {
    let mut config = StatusBarConfig::default();
    config.mode_labels.insert(ModeKind::Normal, "N".to_string());
    let texts = line_texts(&info("a.txt"), 80, &config);
    assert_eq!(texts.first().map(String::as_str), Some("N"));
}

#[test]
fn disabling_colors_keeps_labels_without_badges() {
    let config = StatusBarConfig {
        color_modes: false,
        ..StatusBarConfig::default()
    };
    let counts = diagnostics(&[("E1", super::super::DiagnosticSeverity::Error)]);
    let mut status = info("a.txt");
    status.dirty = true;
    status.readonly = true;
    status.diagnostics = &counts;
    status.git = Some(GitStatusInfo {
        branch: "main",
        operation: None,
        ahead: 0,
        behind: 0,
    });
    status.selection = Some("1 char");
    status.macro_recording = Some('q');
    let segments = build_segments(&status, true, &config);
    assert!(segments
        .iter()
        .all(|segment| segment.style == super::super::SegmentStyle::Default));
    let mode = segments
        .iter()
        .find(|segment| segment.id == SegmentId::Mode)
        .expect("mode");
    assert_eq!(mode.text, "NORMAL");
    assert_eq!(mode.padding, 0);
}

#[test]
fn element_lists_control_order_and_visibility() {
    let config = StatusBarConfig {
        left: vec![SegmentId::File, SegmentId::Mode],
        right: vec![SegmentId::Position],
        ..StatusBarConfig::default()
    };
    let texts = line_texts(&info("a.txt"), 80, &config);
    assert_eq!(texts, vec!["a.txt", "NORMAL", "   1:1  "]);
}

#[test]
fn workspace_diagnostics_are_a_separate_element() {
    let counts = diagnostics(&[("E1", super::super::DiagnosticSeverity::Error)]);
    let mut status = info("a.txt");
    status.diagnostics = &counts;
    status.workspace_diagnostics = Some("workspace E2");
    status.workspace_diagnostics_severity = Some(super::super::DiagnosticSeverity::Error);
    let mut config = StatusBarConfig::default();
    config.left.push(SegmentId::WorkspaceDiagnostics);
    let texts = line_texts(&status, 120, &config);
    assert!(texts.contains(&"workspace E2".to_string()));
}

#[test]
fn a_single_diagnostic_count_is_wrapped_by_pipes() {
    let counts = diagnostics(&[("E1", super::super::DiagnosticSeverity::Error)]);
    let mut status = info("a.txt");
    status.diagnostics = &counts;
    let config = StatusBarConfig {
        left: Vec::new(),
        right: vec![SegmentId::Diagnostics],
        ..StatusBarConfig::default()
    };
    let texts = line_texts(&status, 80, &config);
    assert_eq!(texts, vec!["\u{2502}", "E1", "\u{2502}"]);
}

#[test]
fn diagnostic_counts_use_foreground_styles() {
    let counts = diagnostics(&[("E1", super::super::DiagnosticSeverity::Error)]);
    let mut status = info("a.txt");
    status.diagnostics = &counts;
    let config = StatusBarConfig {
        color_modes: true,
        ..StatusBarConfig::default()
    };
    let segments = build_segments(&status, true, &config);
    let diagnostic = segments
        .iter()
        .find(|segment| segment.id == SegmentId::Diagnostics)
        .expect("diagnostics");
    assert_eq!(
        diagnostic.style,
        super::super::SegmentStyle::DiagnosticText(super::super::DiagnosticSeverity::Error)
    );
    assert_eq!(diagnostic.padding, 0);
}

#[test]
fn encoding_shows_alone_when_there_is_no_filetype() {
    let mut status = info("a.txt");
    status.encoding = Some("utf-8");
    let config = StatusBarConfig {
        left: Vec::new(),
        right: vec![SegmentId::FileType],
        ..StatusBarConfig::default()
    };
    let texts = line_texts(&status, 80, &config);
    assert_eq!(texts, vec!["utf-8"]);
}

#[test]
fn insert_mode_shows_the_insert_badge() {
    let mut status = info("src/main.rs");
    status.mode = "INSERT";
    status.mode_kind = ModeKind::Insert;
    let texts = line_texts(&status, 80, &StatusBarConfig::default());
    assert_eq!(texts.first().map(String::as_str), Some("INSERT"));
}

#[test]
fn plugin_segments_render_in_the_plugins_element() {
    let plugins = [
        super::super::PluginSegment {
            text: "index".to_string(),
            style: crate::frame::DecorationStyle::Info,
        },
        super::super::PluginSegment {
            text: "lint".to_string(),
            style: crate::frame::DecorationStyle::Warning,
        },
    ];
    let mut status = info("a.txt");
    status.plugins = &plugins;
    let texts = line_texts(&status, 120, &StatusBarConfig::default());
    assert!(texts.contains(&"index".to_string()));
    assert!(texts.contains(&"lint".to_string()));
}

#[test]
fn plugin_segments_hide_in_inactive_windows() {
    let plugins = [super::super::PluginSegment {
        text: "index".to_string(),
        style: crate::frame::DecorationStyle::Info,
    }];
    let mut status = info("a.txt");
    status.plugins = &plugins;
    let segments = build_segments(&status, false, &StatusBarConfig::default());
    assert!(!segments
        .iter()
        .any(|segment| segment.id == SegmentId::Plugins));
}

#[test]
fn plugin_segments_follow_the_configured_element_order() {
    let plugins = [super::super::PluginSegment {
        text: "index".to_string(),
        style: crate::frame::DecorationStyle::Info,
    }];
    let mut status = info("a.txt");
    status.plugins = &plugins;
    let config = StatusBarConfig {
        left: vec![SegmentId::File, SegmentId::Plugins, SegmentId::Mode],
        right: vec![SegmentId::Position],
        ..StatusBarConfig::default()
    };
    let texts = line_texts(&status, 80, &config);
    assert_eq!(texts, vec!["a.txt", "index", "NORMAL", "   1:1  "]);
}

#[test]
fn the_file_segment_carries_the_filename_icon() {
    let config = StatusBarConfig::default();
    let mut status = info("main.rs");
    status.icon = Some(crate::icons::for_file("main.rs"));
    let segments = build_segments(&status, true, &config);
    let file = segments
        .iter()
        .find(|segment| segment.id == SegmentId::File)
        .expect("file segment");
    assert_eq!(file.icon, status.icon);
    assert_eq!(file.text, "main.rs");
}
