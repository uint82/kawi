use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use ropey::{Rope, RopeBuilder};
use sha2::{Digest, Sha256};

use crate::line_ending::{self, LineEnding};

const CHUNK_BYTES: usize = 1024 * 1024;
const MAX_UTF8_CARRY: usize = 3;
const MAX_SOURCE_HASH_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct LoadedText {
    pub(crate) rope: Rope,
    pub(crate) source_hash: Option<[u8; 32]>,
    pub(crate) line_ending: LineEnding,
}

pub(crate) fn read_file(path: &Path) -> io::Result<LoadedText> {
    read_chunks_with_hash_limit(path, CHUNK_BYTES, MAX_SOURCE_HASH_BYTES)
}

#[cfg(test)]
fn read_chunks(path: &Path, chunk_bytes: usize) -> io::Result<LoadedText> {
    read_chunks_with_hash_limit(path, chunk_bytes, MAX_SOURCE_HASH_BYTES)
}

fn read_chunks_with_hash_limit(
    path: &Path,
    chunk_bytes: usize,
    max_hash_bytes: u64,
) -> io::Result<LoadedText> {
    let mut file = File::open(path)?;
    let hash_source = file.metadata()?.len() <= max_hash_bytes;
    let mut loader = Loader::new(chunk_bytes, hash_source);
    while loader.read_chunk(&mut file)? {}
    loader.finish()
}

struct Loader {
    hasher: Option<Sha256>,
    normalizer: Normalizer,
    builder: RopeBuilder,
    buf: Vec<u8>,
    carry: usize,
    chunk_bytes: usize,
}

impl Loader {
    fn new(chunk_bytes: usize, hash_source: bool) -> Self {
        Self {
            hasher: hash_source.then(Sha256::new),
            normalizer: Normalizer::new(),
            builder: RopeBuilder::new(),
            buf: vec![0; MAX_UTF8_CARRY + chunk_bytes],
            carry: 0,
            chunk_bytes,
        }
    }

    fn read_chunk(&mut self, file: &mut File) -> io::Result<bool> {
        let end = self.carry + self.chunk_bytes;
        let read = file.read(&mut self.buf[self.carry..end])?;
        if read == 0 {
            return Ok(false);
        }
        let end = self.carry + read;
        if let Some(hasher) = self.hasher.as_mut() {
            hasher.update(&self.buf[self.carry..end]);
        }
        self.carry = self.push_text(end)?;
        Ok(true)
    }

    fn push_text(&mut self, end: usize) -> io::Result<usize> {
        let Self {
            buf,
            normalizer,
            builder,
            ..
        } = self;
        match std::str::from_utf8(&buf[..end]) {
            Ok(text) => {
                normalizer.push(text, builder);
                Ok(0)
            }
            Err(error) => match error.error_len() {
                Some(_) => Err(io::Error::new(ErrorKind::InvalidData, error)),
                None => {
                    let valid = error.valid_up_to();
                    let text = match std::str::from_utf8(&buf[..valid]) {
                        Ok(text) => text,
                        Err(error) => return Err(io::Error::new(ErrorKind::InvalidData, error)),
                    };
                    normalizer.push(text, builder);
                    buf.copy_within(valid..end, 0);
                    Ok(end - valid)
                }
            },
        }
    }

    fn finish(self) -> io::Result<LoadedText> {
        if self.carry > 0 {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "incomplete UTF-8 sequence",
            ));
        }
        let Self {
            hasher,
            mut normalizer,
            mut builder,
            ..
        } = self;
        normalizer.flush(&mut builder);
        let rope = builder.finish();
        let line_ending = normalizer.line_ending(&rope);
        Ok(LoadedText {
            rope,
            source_hash: hasher.map(|hasher| hasher.finalize().into()),
            line_ending,
        })
    }
}

fn contains_carriage_return(text: &str) -> bool {
    text.as_bytes()
        .iter()
        .fold(false, |found, &byte| found | (byte == b'\r'))
}

struct Normalizer {
    pending_cr: bool,
    crlf_count: usize,
}

impl Normalizer {
    fn new() -> Self {
        Self {
            pending_cr: false,
            crlf_count: 0,
        }
    }

    fn push(&mut self, mut text: &str, builder: &mut RopeBuilder) {
        if text.is_empty() {
            return;
        }
        if !self.pending_cr && !contains_carriage_return(text) {
            builder.append(text);
            return;
        }
        if self.pending_cr {
            if let Some(rest) = text.strip_prefix('\n') {
                self.crlf_count += 1;
                builder.append("\n");
                text = rest;
            } else {
                builder.append("\r");
            }
            self.pending_cr = false;
        }
        self.push_body(text, builder);
    }

    fn push_body(&mut self, mut body: &str, builder: &mut RopeBuilder) {
        let trailing_cr = body.ends_with('\r');
        if trailing_cr {
            body = &body[..body.len() - 1];
        }
        if body.contains("\r\n") {
            let normalized = body.replace("\r\n", "\n");
            self.crlf_count += body.len() - normalized.len();
            builder.append(&normalized);
        } else if !body.is_empty() {
            builder.append(body);
        }
        self.pending_cr = trailing_cr;
    }

    fn flush(&mut self, builder: &mut RopeBuilder) {
        if self.pending_cr {
            builder.append("\r");
            self.pending_cr = false;
        }
    }

    fn line_ending(&self, rope: &Rope) -> LineEnding {
        if self.crlf_count == 0 {
            return LineEnding::Lf;
        }
        let newlines = rope.chunks().map(line_ending::newline_count).sum();
        LineEnding::from_counts(newlines, self.crlf_count)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use sha2::{Digest, Sha256};

    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kawi_load_{}_{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("directory");
        let path = dir.join("file.txt");
        fs::write(&path, bytes).expect("write");
        path
    }

    fn load(path: &Path, chunk_bytes: usize) -> LoadedText {
        read_chunks(path, chunk_bytes).expect("load")
    }

    #[test]
    fn loads_empty_file_with_empty_digest() {
        let path = temp_file("empty", b"");
        let loaded = load(&path, 4);
        assert_eq!(loaded.rope.len_bytes(), 0);
        assert_eq!(
            loaded.source_hash,
            Some(<[u8; 32]>::from(Sha256::digest(b"")))
        );
        assert_eq!(loaded.line_ending, LineEnding::Lf);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn normalizes_crlf_split_across_chunks() {
        let path = temp_file("split_crlf", b"a\r\nb\r\n");
        let loaded = load(&path, 2);
        assert_eq!(loaded.rope.to_string(), "a\nb\n");
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn keeps_lone_carriage_returns() {
        let path = temp_file("lone_cr", b"a\rb\r");
        let loaded = load(&path, 1);
        assert_eq!(loaded.rope.to_string(), "a\rb\r");
        assert_eq!(loaded.line_ending, LineEnding::Lf);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn keeps_utf8_split_across_chunks() {
        let path = temp_file("split_utf8", "é\u{1f600}z".as_bytes());
        let loaded = load(&path, 1);
        assert_eq!(loaded.rope.to_string(), "é\u{1f600}z");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn counts_crlf_split_across_multibyte_carry() {
        let path = temp_file("carry_crlf", "é\r\nö\r\n".as_bytes());
        let loaded = load(&path, 2);
        assert_eq!(loaded.rope.to_string(), "é\nö\n");
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn hashes_raw_bytes_before_normalization() {
        let bytes = b"a\r\nb\r\n";
        let path = temp_file("hash", bytes);
        let loaded = load(&path, 3);
        assert_eq!(
            loaded.source_hash,
            Some(<[u8; 32]>::from(Sha256::digest(bytes)))
        );
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn hashes_files_at_the_size_limit() {
        let path = temp_file("hash_limit", b"abcd");
        let loaded = read_chunks_with_hash_limit(&path, 2, 4).expect("load");
        assert_eq!(
            loaded.source_hash,
            Some(<[u8; 32]>::from(Sha256::digest(b"abcd")))
        );
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn skips_hashing_files_over_the_size_limit() {
        let path = temp_file("hash_limit_skip", b"abcde");
        let loaded = read_chunks_with_hash_limit(&path, 2, 4).expect("load");
        assert_eq!(loaded.source_hash, None);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn rejects_invalid_utf8() {
        let path = temp_file("invalid", &[0xff, 0xfe]);
        let error = read_chunks(&path, 1).expect_err("invalid utf8");
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn rejects_truncated_utf8_at_eof() {
        let path = temp_file("truncated", &[0xe2, 0x82]);
        let error = read_chunks(&path, 1).expect_err("truncated utf8");
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn preserves_bom_and_missing_final_newline() {
        let path = temp_file("bom", "\u{feff}a".as_bytes());
        let loaded = load(&path, 1);
        assert_eq!(loaded.rope.to_string(), "\u{feff}a");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }
}
