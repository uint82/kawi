//! Incremental path-record parser.
//!
//! Output arrives in arbitrary chunks, so a record, a delimiter, or a UTF-8
//! scalar can be split across calls. Only the unfinished record is retained.
//! Oversized records are discarded as soon as the cap is crossed so a broken
//! lister cannot make the guest buffer unbounded output.

use crate::adapter::Framing;

/// Raw record limit before stripping a relative prefix.
pub const MAX_RECORD_BYTES: usize = 4096;

/// Sticky warnings collected while parsing one job's output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParserFlags {
    pub host_truncated: bool,
    pub record_overflow: bool,
}

pub struct Parser {
    framing: Framing,
    pending: Vec<u8>,
    pending_carriage_return: bool,
    overflowed: bool,
    flags: ParserFlags,
}

impl Parser {
    pub fn new(framing: Framing) -> Self {
        Self {
            framing,
            pending: Vec::new(),
            pending_carriage_return: false,
            overflowed: false,
            flags: ParserFlags::default(),
        }
    }

    /// Feed one stdout chunk and return the records completed by it.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut paths = Vec::new();
        for &byte in chunk {
            match self.framing {
                Framing::Nul => {
                    if byte == 0 {
                        self.finish_record(&mut paths);
                    } else {
                        self.append(byte);
                    }
                }
                Framing::CrLf => {
                    if byte == b'\n' {
                        self.pending_carriage_return = false;
                        self.finish_record(&mut paths);
                    } else {
                        self.flush_carriage_return();
                        if byte == b'\r' {
                            self.pending_carriage_return = true;
                        } else {
                            self.append(byte);
                        }
                    }
                }
            }
        }
        paths
    }

    /// Flush a final record that had no trailing delimiter. A dangling
    /// carriage return is treated as a record-ending delimiter.
    pub fn finish(&mut self) -> Vec<String> {
        let mut paths = Vec::new();
        self.pending_carriage_return = false;
        self.finish_record(&mut paths);
        self.pending_carriage_return = false;
        paths
    }

    pub fn note_host_truncation(&mut self) {
        self.flags.host_truncated = true;
    }

    pub fn flags(&self) -> ParserFlags {
        self.flags
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    // A CR is only a record terminator when the next byte is LF. Holding it
    // for one byte preserves interior CR bytes in LF-only output.
    fn flush_carriage_return(&mut self) {
        if self.pending_carriage_return {
            self.pending_carriage_return = false;
            self.append(b'\r');
        }
    }

    fn append(&mut self, byte: u8) {
        if self.overflowed {
            return;
        }
        if self.pending.len() >= MAX_RECORD_BYTES {
            self.overflowed = true;
            self.flags.record_overflow = true;
            self.pending.clear();
            return;
        }
        self.pending.push(byte);
    }

    fn finish_record(&mut self, paths: &mut Vec<String>) {
        if self.overflowed {
            self.overflowed = false;
            self.pending.clear();
            return;
        }
        let start = relative_prefix_len(&self.pending);
        if self.pending.len() > start {
            let record = String::from_utf8_lossy(&self.pending[start..]).into_owned();
            paths.push(record);
        }
        self.pending.clear();
    }
}

fn relative_prefix_len(record: &[u8]) -> usize {
    if record.len() >= 2 && record[0] == b'.' && matches!(record[1], b'/' | b'\\') {
        2
    } else {
        0
    }
}

#[cfg(test)]
mod tests;
