use super::{Parser, MAX_RECORD_BYTES};
use crate::adapter::Framing;

fn parse_in_splits(framing: Framing, input: &[u8], split: usize) -> Vec<String> {
    let mut parser = Parser::new(framing);
    let mut output = parser.push(&input[..split]);
    output.extend(parser.push(&input[split..]));
    output.extend(parser.finish());
    output
}

fn parse_byte_by_byte(framing: Framing, input: &[u8]) -> Vec<String> {
    let mut parser = Parser::new(framing);
    let mut output = Vec::new();
    for byte in input {
        output.extend(parser.push(&[*byte]));
    }
    output.extend(parser.finish());
    output
}

#[test]
fn parses_nul_records_and_skips_empty_ones() {
    let mut parser = Parser::new(Framing::Nul);
    let mut output = parser.push(b"one\0\0two\0three");
    output.extend(parser.finish());
    assert_eq!(output, vec!["one", "two", "three"]);
}

#[test]
fn keeps_unusual_filename_bytes_in_nul_records() {
    let mut parser = Parser::new(Framing::Nul);
    let records = parser.push(b"a\nb\tc\r\0space name\0quote'\"\0back\\slash\0");
    assert_eq!(
        records,
        vec![
            "a\nb\tc\r".to_string(),
            "space name".to_string(),
            "quote'\"".to_string(),
            "back\\slash".to_string(),
        ]
    );
}

#[test]
fn parses_every_split_of_nul_records_and_delimiters() {
    let input = "caf\u{e9}\0dir/name\0".as_bytes();
    let expected = vec!["caf\u{e9}".to_string(), "dir/name".to_string()];
    for split in 0..=input.len() {
        assert_eq!(parse_in_splits(Framing::Nul, input, split), expected);
    }
    assert_eq!(parse_byte_by_byte(Framing::Nul, input), expected);
}

#[test]
fn crlf_framing_strips_crlf_and_accepts_its_splits() {
    let input = b"one\r\ntwo\r\n";
    let expected = vec!["one".to_string(), "two".to_string()];
    for split in 0..=input.len() {
        assert_eq!(parse_in_splits(Framing::CrLf, input, split), expected);
    }
    assert_eq!(parse_byte_by_byte(Framing::CrLf, input), expected);
}

#[test]
fn crlf_framing_keeps_missing_final_delimiter() {
    let mut parser = Parser::new(Framing::CrLf);
    assert_eq!(parser.push(b"one\r\ntwo"), vec!["one".to_string()]);
    assert_eq!(parser.finish(), vec!["two".to_string()]);
    assert!(parser.finish().is_empty());
}

#[test]
fn crlf_framing_removes_only_one_record_ending_carriage_return() {
    let mut parser = Parser::new(Framing::CrLf);
    assert_eq!(
        parser.push(b"interior\rcr\r\r\ntrailing\r"),
        vec!["interior\rcr\r".to_string()]
    );
    assert_eq!(parser.finish(), vec!["trailing".to_string()]);
}

#[test]
fn crlf_framing_also_accepts_lf_records() {
    let mut parser = Parser::new(Framing::CrLf);
    let mut output = parser.push(b"one\ntwo\n");
    output.extend(parser.finish());
    assert_eq!(output, vec!["one".to_string(), "two".to_string()]);
}

#[test]
fn crlf_framing_skips_empty_records() {
    let mut parser = Parser::new(Framing::CrLf);
    let mut output = parser.push(b"\r\n\nalpha\r\n\r\nbeta\n\n");
    output.extend(parser.finish());
    assert_eq!(output, vec!["alpha".to_string(), "beta".to_string()]);
}

#[test]
fn strips_one_relative_prefix_and_discards_empty_results() {
    let mut parser = Parser::new(Framing::Nul);
    let mut output = parser.push(b"./src/./x\0.\\win\\x\0../x\0/./x\0./\0.\\\0./.\0");
    output.extend(parser.finish());
    assert_eq!(
        output,
        vec![
            "src/./x".to_string(),
            "win\\x".to_string(),
            "../x".to_string(),
            "/./x".to_string(),
            ".".to_string(),
        ]
    );
}

#[test]
fn accepts_a_record_at_the_size_limit() {
    let record = "a".repeat(MAX_RECORD_BYTES);
    let mut input = record.clone().into_bytes();
    input.push(0);
    let mut parser = Parser::new(Framing::Nul);
    let output = parser.push(&input);
    assert_eq!(output, vec![record]);
    assert!(!parser.flags().record_overflow);
}

#[test]
fn drops_an_oversized_record_and_continues() {
    let record = "a".repeat(MAX_RECORD_BYTES + 1);
    let mut parser = Parser::new(Framing::Nul);
    let mut output = parser.push(record.as_bytes());
    output.extend(parser.push(b"\0after\0"));
    assert_eq!(output, vec!["after".to_string()]);
    assert!(parser.flags().record_overflow);
    assert!(!parser.flags().host_truncated);
}

#[test]
fn oversized_records_do_not_grow_the_pending_buffer() {
    let mut parser = Parser::new(Framing::Nul);
    let output = parser.push(&vec![b'x'; MAX_RECORD_BYTES * 10]);
    assert!(output.is_empty());
    assert!(parser.pending_len() <= MAX_RECORD_BYTES);
    assert!(parser.flags().record_overflow);
    assert!(parser.finish().is_empty());
}

#[test]
fn crlf_ending_carriage_return_does_not_overflow_a_full_record() {
    let record = "a".repeat(MAX_RECORD_BYTES);
    let mut input = record.clone().into_bytes();
    input.extend_from_slice(b"\r\n");
    let mut parser = Parser::new(Framing::CrLf);
    assert_eq!(parser.push(&input), vec![record]);
    assert!(!parser.flags().record_overflow);
}

#[test]
fn reports_host_truncation_separately() {
    let mut parser = Parser::new(Framing::Nul);
    parser.note_host_truncation();
    assert_eq!(
        parser.flags(),
        super::ParserFlags {
            host_truncated: true,
            record_overflow: false,
        }
    );
}

#[test]
fn crlf_framing_preserves_interior_carriage_returns_and_unicode_splits() {
    let input = "caf\u{e9}\r\nline\rname\u{1f600}\r\n".as_bytes();
    let expected = vec!["caf\u{e9}".to_string(), "line\rname\u{1f600}".to_string()];
    for split in 0..=input.len() {
        assert_eq!(parse_in_splits(Framing::CrLf, input, split), expected);
    }
    assert_eq!(parse_byte_by_byte(Framing::CrLf, input), expected);
}
