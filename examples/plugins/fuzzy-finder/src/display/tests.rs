use super::{
    escape_path, grep_row, grep_title, message, notice, row, rows, status, title, ListState,
    StatusInfo, CLIP_MARKER, GREP_TITLE_PREFIX, MAX_DISPLAY_PATH_BYTES, MAX_GREP_PATH_BYTES,
    MAX_GREP_ROW_BYTES, MAX_ROWS, MAX_STATUS_BYTES, MAX_TITLE_BYTES, QUERY_LIMIT_NOTICE,
    TITLE_PREFIX, TRUNCATION_WARNING,
};

fn info<'a>(
    matches: usize,
    shown: usize,
    selected: Option<usize>,
    state: ListState,
) -> StatusInfo<'a> {
    StatusInfo {
        matches,
        shown,
        selected,
        state,
        truncated: false,
        notice: None,
    }
}

#[test]
fn escapes_backslash_and_control_families() {
    let path = "a\\b\u{0}\t\n\r\u{1b}\u{7f}\u{85}c";
    assert_eq!(escape_path(path), r"a\\b\x00\x09\x0A\x0D\x1B\x7F\x85c");
}

#[test]
fn escapes_escape_sequences_and_literal_backslashes_differently() {
    assert_eq!(escape_path("\u{1b}[31mred"), r"\x1B[31mred");
    assert_eq!(escape_path("\\x1B[31m"), r"\\x1B[31m");
}

#[test]
fn escapes_line_separators_and_bidi_formatting() {
    let path =
        "a\u{2028}b\u{2029}c\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}d";
    assert_eq!(
        escape_path(path),
        r"a\u{2028}b\u{2029}c\u{061C}\u{200E}\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\u{2066}\u{2067}\u{2068}\u{2069}d"
    );
}

#[test]
fn keeps_printable_unicode() {
    assert_eq!(escape_path("caf\u{e9}/\u{1f600}"), "caf\u{e9}/\u{1f600}");
}

#[test]
fn does_not_clip_a_path_at_the_display_limit() {
    let path = "a".repeat(MAX_DISPLAY_PATH_BYTES);
    let escaped = escape_path(&path);
    assert_eq!(escaped.len(), MAX_DISPLAY_PATH_BYTES);
    assert!(!escaped.ends_with(CLIP_MARKER));
}

#[test]
fn clips_one_byte_past_the_display_limit() {
    let path = "a".repeat(MAX_DISPLAY_PATH_BYTES + 1);
    let escaped = escape_path(&path);
    assert_eq!(escaped.len(), MAX_DISPLAY_PATH_BYTES);
    assert!(escaped.ends_with(CLIP_MARKER));
    assert_eq!(
        &escaped[..MAX_DISPLAY_PATH_BYTES - CLIP_MARKER.len()],
        "a".repeat(MAX_DISPLAY_PATH_BYTES - CLIP_MARKER.len())
    );
}

#[test]
fn clips_on_a_utf8_boundary_before_the_marker() {
    let path = "\u{e9}".repeat(600);
    let escaped = escape_path(&path);
    assert!(escaped.len() <= MAX_DISPLAY_PATH_BYTES);
    assert!(escaped.ends_with(CLIP_MARKER));
    let prefix = &escaped[..escaped.len() - CLIP_MARKER.len()];
    assert!(prefix.len() <= MAX_DISPLAY_PATH_BYTES - CLIP_MARKER.len());
    assert!(prefix.chars().all(|character| character == '\u{e9}'));
}

#[test]
fn escaping_does_not_change_the_raw_path() {
    let raw = "line\nbreak";
    let displayed = escape_path(raw);
    assert_eq!(raw, "line\nbreak");
    assert_ne!(displayed, raw);
    assert_eq!(row(raw), displayed);
}

#[test]
fn title_keeps_prefix_and_short_query() {
    assert_eq!(title(""), TITLE_PREFIX);
    assert_eq!(title("src/main.rs"), "Find Files: src/main.rs");
}

#[test]
fn title_keeps_the_display_safe_tail_of_a_long_query() {
    let query = format!("{}Z", "a".repeat(500));
    let rendered = title(&query);
    assert!(rendered.starts_with(TITLE_PREFIX));
    assert!(rendered.len() <= MAX_TITLE_BYTES);
    assert!(rendered.ends_with('Z'));
}

#[test]
fn title_tail_stays_on_a_utf8_boundary() {
    let query = format!("{}\u{1f600}", "a".repeat(250));
    let rendered = title(&query);
    assert!(rendered.starts_with(TITLE_PREFIX));
    assert!(rendered.len() <= MAX_TITLE_BYTES);
    assert!(rendered.ends_with('\u{1f600}'));
}

#[test]
fn title_escapes_bidi_and_control_characters() {
    let rendered = title("\u{202e}ab\u{1b}");
    assert!(rendered.contains(r"\u{202E}ab\x1B"));
    assert!(!rendered.contains('\u{202e}'));
    assert!(!rendered.contains('\u{1b}'));
}

#[test]
fn status_contains_counts_position_state_and_truncation() {
    let mut status_info = info(12, 10, Some(2), ListState::Complete);
    assert_eq!(status(&status_info), "12 matches | 3/10 | complete");
    status_info.selected = None;
    assert_eq!(status(&status_info), "12 matches | 0/10 | complete");
    status_info.truncated = true;
    assert!(status(&status_info).contains(TRUNCATION_WARNING));
    status_info.shown = 0;
    status_info.selected = Some(3);
    assert_eq!(
        status(&status_info),
        "12 matches | 0/0 | complete | truncated"
    );
}

#[test]
fn status_clamps_selected_to_shown_rows() {
    let status_info = info(10, 4, Some(99), ListState::Partial);
    assert_eq!(status(&status_info), "10 matches | 4/4 | partial");
}

#[test]
fn status_distinguishes_every_list_state() {
    let states = [
        ListState::Idle,
        ListState::Loading,
        ListState::Partial,
        ListState::Complete,
        ListState::Incomplete,
    ];
    let labels: Vec<_> = states
        .into_iter()
        .map(|state| status(&info(0, 0, None, state)))
        .collect();
    for (index, label) in labels.iter().enumerate() {
        assert_eq!(
            label,
            &format!("0 matches | 0/0 | {}", states[index].label())
        );
    }
}

#[test]
fn status_bounds_and_escapes_notices() {
    let mut status_info = info(7, 5, Some(0), ListState::Loading);
    status_info.notice = Some(QUERY_LIMIT_NOTICE);
    assert_eq!(
        status(&status_info),
        "7 matches | 1/5 | loading | query limit reached"
    );
    status_info.notice = Some("bad\u{1b}[31m");
    let rendered = status(&status_info);
    assert!(!rendered.contains('\u{1b}'));
    assert!(rendered.contains(r"\x1B[31m"));
}

#[test]
fn status_clips_a_long_notice_without_losing_required_fields() {
    let mut status_info = info(42, 9, Some(1), ListState::Complete);
    status_info.truncated = true;
    let long_notice = "x".repeat(2000);
    status_info.notice = Some(&long_notice);
    let rendered = status(&status_info);
    assert!(rendered.len() <= MAX_STATUS_BYTES);
    assert!(rendered.starts_with("42 matches | 2/9 | complete | truncated"));
    assert!(rendered.ends_with(CLIP_MARKER));
}

#[test]
fn rows_are_bounded_and_below_the_overlay_content_budget() {
    let path = "a".repeat(MAX_DISPLAY_PATH_BYTES);
    let built = rows(std::iter::repeat_n(path.as_str(), MAX_ROWS + 50));
    assert_eq!(built.len(), MAX_ROWS);
    assert!(built
        .iter()
        .all(|line| line.len() == MAX_DISPLAY_PATH_BYTES));
    let total: usize = built.iter().map(String::len).sum();
    assert_eq!(total, MAX_ROWS * MAX_DISPLAY_PATH_BYTES);
    assert!(total < 1024 * 1024);
}

#[test]
fn title_drops_whole_escapes_at_the_tail_boundary() {
    let query = "\u{202e}".repeat(100);
    let rendered = title(&query);
    assert!(rendered.len() <= MAX_TITLE_BYTES);
    let tail = rendered
        .strip_prefix(TITLE_PREFIX)
        .expect("title keeps its prefix");
    assert_eq!(tail.matches(r"\u{202E}").count(), 30);
    assert!(tail.starts_with(r"\u{202E}"));
}

#[test]
fn notice_bounds_detail_and_keeps_its_prefix() {
    let detail = "x".repeat(2000);
    let rendered = notice("open failed: ", &detail);
    assert!(rendered.len() <= MAX_STATUS_BYTES);
    assert!(rendered.starts_with("open failed: "));
    assert!(rendered.ends_with(CLIP_MARKER));
    assert_eq!(notice("open: ", "short"), "open: short");
}

#[test]
fn terminal_message_escapes_controls_and_stays_bounded() {
    let rendered = message("bad\u{1b}[31m\n");
    assert!(!rendered.contains('\u{1b}'));
    assert!(rendered.contains(r"\x1B[31m"));
    let bounded = message(&"x".repeat(2000));
    assert!(bounded.len() <= MAX_STATUS_BYTES);
    assert!(bounded.ends_with(CLIP_MARKER));
}

#[test]
fn grep_title_uses_its_own_prefix_and_escapes_the_tail() {
    assert_eq!(grep_title(""), GREP_TITLE_PREFIX);
    let rendered = grep_title("\u{202e}needle");
    assert!(rendered.starts_with(GREP_TITLE_PREFIX));
    assert!(rendered.contains(r"\u{202E}needle"));
    assert!(rendered.len() <= MAX_TITLE_BYTES);
}

#[test]
fn grep_row_formats_position_and_escapes_path_and_text() {
    let rendered = grep_row("a\nb\u{1b}", 12, 3, "hit\t\u{1b}[31m");
    assert_eq!(rendered, r"a\x0Ab\x1B:12:3:hit\x09\x1B[31m");
}

#[test]
fn grep_row_clips_path_and_text_before_the_row_cap() {
    let long_path = "p".repeat(MAX_GREP_PATH_BYTES + 50);
    let long_text = "t".repeat(MAX_GREP_ROW_BYTES + 50);
    let rendered = grep_row(&long_path, 1, 2, &long_text);
    assert!(rendered.len() <= MAX_GREP_ROW_BYTES);
    assert!(rendered.ends_with(CLIP_MARKER));
    assert!(rendered.contains(":1:2:"));
    let before_position = rendered.split(":1:2:").next().expect("path");
    assert_eq!(before_position.len(), MAX_GREP_PATH_BYTES);
    assert!(before_position.ends_with(CLIP_MARKER));
}

#[test]
fn grep_row_keeps_an_exact_row_fit_whole() {
    let path = "p".repeat(MAX_GREP_PATH_BYTES);
    let prefix = format!("{path}:12:1234:");
    let text = "t".repeat(MAX_GREP_ROW_BYTES - prefix.len());
    let rendered = grep_row(&path, 12, 1234, &text);
    assert_eq!(rendered.len(), MAX_GREP_ROW_BYTES);
    assert!(!rendered.ends_with(CLIP_MARKER));
}
