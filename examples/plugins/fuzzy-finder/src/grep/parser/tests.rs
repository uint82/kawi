use super::{GrepParser, GrepRecord, MAX_MATCH_TEXT_BYTES, MAX_NUMBER_DIGITS, MAX_PATH_BYTES};

fn encoded(path: &str, line: u32, column: u32, text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(path.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(line.to_string().as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(column.to_string().as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(b'\n');
    bytes
}

fn parse_all(input: &[u8]) -> (Vec<GrepRecord>, super::ParserFlags) {
    let mut parser = GrepParser::new();
    let mut records = parser.push(input);
    records.extend(parser.finish());
    (records, parser.flags())
}

fn record(path: &str, line: u32, column: u32, text: &str) -> GrepRecord {
    GrepRecord {
        path: path.to_string(),
        line,
        column,
        text: text.to_string(),
    }
}

#[test]
fn parses_the_null_separated_match_format() {
    let bytes = encoded("src/lib.rs", 12, 5, "let value = 1;");
    let (records, flags) = parse_all(&bytes);
    assert_eq!(records, vec![record("src/lib.rs", 12, 5, "let value = 1;")]);
    assert_eq!(flags, super::ParserFlags::default());
}

#[test]
fn preserves_colons_newlines_controls_and_spaces_in_paths() {
    let path = "dir/a:b\nc\td \u{1b}[31m.rs";
    let text = "match: with\ttab and \u{1b}";
    let (records, flags) = parse_all(&encoded(path, 1, 1, text));
    assert_eq!(records, vec![record(path, 1, 1, text)]);
    assert!(!flags.malformed);
}

#[test]
fn strips_one_cr_before_lf_and_keeps_interior_cr() {
    let mut bytes = encoded("a.rs", 2, 3, "line");
    bytes.pop();
    bytes.extend_from_slice(b"\r\n");
    let (records, _) = parse_all(&bytes);
    assert_eq!(records[0].text, "line");
    let (records, _) = parse_all(&encoded("a.rs", 2, 3, "a\rb"));
    assert_eq!(records[0].text, "a\rb");
}

#[test]
fn a_final_carriage_return_without_lf_stays_in_the_text() {
    let mut bytes = encoded("a.rs", 2, 3, "line");
    bytes.pop();
    bytes.push(b'\r');
    let (records, _) = parse_all(&bytes);
    assert_eq!(records[0].text, "line\r");
}

#[test]
fn output_can_be_split_at_any_byte_boundary() {
    let bytes = encoded("caf\u{e9}/\u{1f600}.rs", 20, 7, "x\u{1f600}y");
    let mut parser = GrepParser::new();
    let mut records = Vec::new();
    for byte in &bytes {
        records.extend(parser.push(&[*byte]));
    }
    records.extend(parser.finish());
    assert_eq!(
        records,
        vec![record("caf\u{e9}/\u{1f600}.rs", 20, 7, "x\u{1f600}y")]
    );
    assert_eq!(parser.flags(), super::ParserFlags::default());
}

#[test]
fn invalid_utf8_is_replaced_without_losing_record_boundaries() {
    let mut bytes = b"bad\xffname\0".to_vec();
    bytes.extend_from_slice(b"3\0");
    bytes.extend_from_slice(b"2\0");
    bytes.extend_from_slice(b"te\xfext\n");
    let (records, flags) = parse_all(&bytes);
    assert_eq!(
        records,
        vec![record("bad\u{fffd}name", 3, 2, "te\u{fffd}xt")]
    );
    assert!(!flags.malformed);
    assert!(!flags.record_overflow);
}

#[test]
fn flushes_a_final_text_field_without_a_trailing_newline() {
    let mut bytes = encoded("a.rs", 1, 1, "tail");
    bytes.pop();
    let (records, flags) = parse_all(&bytes);
    assert_eq!(records, vec![record("a.rs", 1, 1, "tail")]);
    assert!(!flags.malformed);
}

#[test]
fn incomplete_earlier_fields_are_malformed() {
    for bytes in [b"path".as_slice(), b"path\0", b"path\0x"] {
        let (records, flags) = parse_all(bytes);
        assert!(records.is_empty());
        assert!(flags.malformed, "{bytes:?}");
    }
}

#[test]
fn an_unexpected_lf_does_not_skip_the_next_record() {
    let mut bytes = b"a\x001\n".to_vec();
    bytes.extend_from_slice(&encoded("b", 2, 3, "ok"));
    let (records, flags) = parse_all(&bytes);
    assert_eq!(records, vec![record("b", 2, 3, "ok")]);
    assert!(flags.malformed);
}

#[test]
fn malformed_records_are_skipped_until_the_next_line() {
    let mut bytes = b"a\0x\0y\0text\n".to_vec();
    bytes.extend_from_slice(&encoded("b", 1, 2, "ok"));
    let (records, flags) = parse_all(&bytes);
    assert_eq!(records, vec![record("b", 1, 2, "ok")]);
    assert!(flags.malformed);
}

#[test]
fn accepts_the_largest_line_number() {
    let bytes = encoded("a", u32::MAX, 1, "text");
    let (records, flags) = parse_all(&bytes);
    assert_eq!(records, vec![record("a", u32::MAX, 1, "text")]);
    assert_eq!(flags, super::ParserFlags::default());
}

#[test]
fn zero_and_unparseable_numbers_are_rejected() {
    for input in [
        b"a\x000\x001\x00text\n".as_slice(),
        b"a\x00x\x001\x00text\n".as_slice(),
        b"a\x001\x000\x00text\n".as_slice(),
    ] {
        let (records, flags) = parse_all(input);
        assert!(records.is_empty(), "{input:?}");
        assert!(flags.malformed, "{input:?}");
    }
}

#[test]
fn an_overflowing_number_marks_the_record_overflowed() {
    let mut bytes = b"a\0".to_vec();
    bytes.extend_from_slice(&vec![b'9'; MAX_NUMBER_DIGITS + 1]);
    bytes.extend_from_slice(b"\0");
    bytes.extend_from_slice(&encoded("", 1, 1, "text"));
    let (records, flags) = parse_all(&bytes);
    assert!(records.is_empty());
    assert!(flags.record_overflow);
    assert!(!flags.malformed);
}

#[test]
fn path_and_text_caps_keep_exact_fits_and_drop_one_more() {
    let path = "p".repeat(MAX_PATH_BYTES);
    let text = "t".repeat(MAX_MATCH_TEXT_BYTES);
    let (records, flags) = parse_all(&encoded(&path, 1, 1, &text));
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path.len(), MAX_PATH_BYTES);
    assert_eq!(records[0].text.len(), MAX_MATCH_TEXT_BYTES);
    assert!(!flags.record_overflow);

    let (records, flags) = parse_all(&encoded(&"p".repeat(MAX_PATH_BYTES + 1), 1, 1, "x"));
    assert!(records.is_empty());
    assert!(flags.record_overflow);

    let (records, flags) = parse_all(&encoded("p", 1, 1, &"t".repeat(MAX_MATCH_TEXT_BYTES + 1)));
    assert!(records.is_empty());
    assert!(flags.record_overflow);

    let mut crlf = encoded("p", 1, 1, &text);
    crlf.pop();
    crlf.extend_from_slice(b"\r\n");
    let (records, flags) = parse_all(&crlf);
    assert_eq!(records[0].text.len(), MAX_MATCH_TEXT_BYTES);
    assert!(!flags.record_overflow);
}

#[test]
fn host_truncation_is_sticky() {
    let mut parser = GrepParser::new();
    parser.note_host_truncation();
    parser.push(b"a\0");
    parser.finish();
    assert!(parser.flags().host_truncated);
    assert!(parser.flags().malformed);
}

#[test]
fn empty_paths_and_empty_fields_are_malformed() {
    let (records, flags) = parse_all(&encoded("", 1, 1, "text"));
    assert!(records.is_empty());
    assert!(flags.malformed);

    let (records, flags) = parse_all(b"a\0\0\0text\n");
    assert!(records.is_empty());
    assert!(flags.malformed);
}
