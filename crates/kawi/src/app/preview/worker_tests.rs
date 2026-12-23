use super::*;

fn load(request: PreviewRequest) -> PreviewFile {
    load_preview(request, &|| false).expect("preview result")
}

fn request(path: &str, text: Option<&str>, focus: usize, anchor: usize) -> PreviewRequest {
    PreviewRequest {
        id: 1,
        path: PathBuf::from(path),
        text: text.map(Rope::from_str),
        position: PreviewPosition {
            focus_line: focus,
            anchor_line: anchor,
        },
    }
}

#[test]
fn previews_the_open_buffer_text() {
    let result = load(request("ignored.rs", Some("one\ntwo\nthree\n"), 1, 1));
    assert_eq!(result.lines, ["one", "two", "three"]);
    assert_eq!(result.focus_line, 1);
    assert_eq!(result.total_lines, 3);
}

#[test]
fn clamps_the_focus_line() {
    let result = load(request("ignored.rs", Some("one\n"), 99, 0));
    assert_eq!(result.focus_line, 0);
}

#[test]
fn previews_a_trailing_newline_without_an_extra_line() {
    let result = load(request("ignored.rs", Some("one\ntwo\n"), 1, 1));
    assert_eq!(result.lines, ["one", "two"]);
    assert_eq!(result.total_lines, 2);
}

#[test]
fn previews_a_blank_last_line() {
    let result = load(request("ignored.rs", Some("one\n\n"), 1, 1));
    assert_eq!(result.lines, ["one", ""]);
    assert_eq!(result.total_lines, 2);
}

#[test]
fn previews_a_file_without_a_trailing_newline() {
    let result = load(request("ignored.rs", Some("one\ntwo"), 1, 1));
    assert_eq!(result.lines, ["one", "two"]);
    assert_eq!(result.total_lines, 2);
}

#[test]
fn previews_an_empty_file_as_one_empty_line() {
    let result = load(request("ignored.rs", Some(""), 0, 0));
    assert_eq!(result.lines, [""]);
    assert_eq!(result.total_lines, 1);
}

#[test]
fn a_cancelled_file_request_returns_no_preview() {
    let path = temp_path("cancelled");
    let request = request(&path.to_string_lossy(), None, 0, 0);
    assert!(load_preview(request, &|| true).is_none());
}

#[test]
fn a_cancelled_buffer_request_returns_no_preview() {
    let request = request("ignored.rs", Some("one\ntwo\n"), 0, 0);
    assert!(load_preview(request, &|| true).is_none());
}

#[test]
fn reports_binary_files() {
    let path = temp_path("binary");
    fs::write(&path, b"a\0b").expect("write");
    let result = load(request(&path.to_string_lossy(), None, 0, 0));
    assert_eq!(
        result.error.as_deref(),
        Some("binary files cannot be previewed")
    );
    fs::remove_file(path).expect("cleanup");
}

#[test]
fn reports_oversized_files() {
    let path = temp_path("large");
    let file = fs::File::create(&path).expect("file");
    file.set_len(MAX_PREVIEW_BYTES + 1).expect("size");
    let result = load(request(&path.to_string_lossy(), None, 0, 0));
    assert_eq!(
        result.error.as_deref(),
        Some("file is too large to preview")
    );
    fs::remove_file(path).expect("cleanup");
}

#[test]
fn anchors_the_slice_away_from_the_focus_line() {
    let text = "line\n".repeat(3_000);
    let result = load(request("ignored.rs", Some(&text), 50, 1_500));
    assert_eq!((result.first_line, result.focus_line), (500, 50));
    assert_eq!(result.lines.len(), 2_001);
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "kawi_preview_{name}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ))
}
