pub const MAX_PATH_BYTES: usize = 4096;
pub const MAX_MATCH_TEXT_BYTES: usize = 4096;
pub const MAX_NUMBER_DIGITS: usize = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParserFlags {
    pub host_truncated: bool,
    pub record_overflow: bool,
    pub malformed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepRecord {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Path,
    Line,
    Column,
    Text,
}

pub struct GrepParser {
    field: Field,
    path: Vec<u8>,
    number: Vec<u8>,
    text: Vec<u8>,
    line: u32,
    column: u32,
    skip_record: bool,
    flags: ParserFlags,
}

impl Default for GrepParser {
    fn default() -> Self {
        Self::new()
    }
}

impl GrepParser {
    pub fn new() -> Self {
        Self {
            field: Field::Path,
            path: Vec::new(),
            number: Vec::new(),
            text: Vec::new(),
            line: 0,
            column: 0,
            skip_record: false,
            flags: ParserFlags::default(),
        }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<GrepRecord> {
        let mut matches = Vec::new();
        for &byte in chunk {
            if self.skip_record {
                if byte == b'\n' {
                    self.reset_record();
                }
                continue;
            }
            match self.field {
                Field::Path => self.push_path(byte),
                Field::Line => self.push_line(byte),
                Field::Column => self.push_column(byte),
                Field::Text => self.push_text(byte, &mut matches),
            }
        }
        matches
    }

    pub fn finish(&mut self) -> Vec<GrepRecord> {
        let mut matches = Vec::new();
        if !self.skip_record {
            if self.field == Field::Text {
                self.finish_text(&mut matches, false);
            } else if self.field != Field::Path || !self.path.is_empty() {
                self.flags.malformed = true;
            }
        }
        self.reset_record();
        matches
    }

    pub fn note_host_truncation(&mut self) {
        self.flags.host_truncated = true;
    }

    pub fn flags(&self) -> ParserFlags {
        self.flags
    }

    fn push_path(&mut self, byte: u8) {
        if byte == 0 {
            self.field = Field::Line;
            return;
        }
        if self.path.len() >= MAX_PATH_BYTES {
            self.overflow_record();
            return;
        }
        self.path.push(byte);
    }

    fn push_line(&mut self, byte: u8) {
        if byte == 0 {
            match parse_number(&self.number) {
                Some(line) => {
                    self.line = line;
                    self.number.clear();
                    self.field = Field::Column;
                }
                None => self.malformed_record(),
            }
            return;
        }
        self.push_number(byte, Field::Line);
    }

    fn push_column(&mut self, byte: u8) {
        if byte == 0 {
            match parse_number(&self.number) {
                Some(column) => {
                    self.column = column;
                    self.number.clear();
                    self.field = Field::Text;
                }
                None => self.malformed_record(),
            }
            return;
        }
        self.push_number(byte, Field::Column);
    }

    fn push_number(&mut self, byte: u8, field: Field) {
        if byte == b'\n' {
            self.flags.malformed = true;
            self.reset_record();
            return;
        }
        if self.number.len() >= MAX_NUMBER_DIGITS {
            self.overflow_record();
            return;
        }
        if !byte.is_ascii_digit() {
            self.malformed_record();
            return;
        }
        self.number.push(byte);
        self.field = field;
    }

    fn push_text(&mut self, byte: u8, matches: &mut Vec<GrepRecord>) {
        if byte == b'\n' {
            self.finish_text(matches, true);
            return;
        }
        if self.text.len() == MAX_MATCH_TEXT_BYTES && byte == b'\r' {
            self.text.push(byte);
            return;
        }
        if self.text.len() >= MAX_MATCH_TEXT_BYTES {
            self.overflow_record();
            return;
        }
        self.text.push(byte);
    }

    fn finish_text(&mut self, matches: &mut Vec<GrepRecord>, terminated: bool) {
        if terminated && self.text.last() == Some(&b'\r') {
            self.text.pop();
        }
        let path = String::from_utf8_lossy(&self.path).into_owned();
        let text = String::from_utf8_lossy(&self.text).into_owned();
        if path.len() > MAX_PATH_BYTES || text.len() > MAX_MATCH_TEXT_BYTES {
            self.flags.record_overflow = true;
        } else if path.is_empty() || self.line == 0 || self.column == 0 {
            self.flags.malformed = true;
        } else {
            matches.push(GrepRecord {
                path,
                line: self.line,
                column: self.column,
                text,
            });
        }
        self.reset_record();
    }

    fn malformed_record(&mut self) {
        self.flags.malformed = true;
        self.clear_record();
        self.skip_record = true;
    }

    fn overflow_record(&mut self) {
        self.flags.record_overflow = true;
        self.clear_record();
        self.skip_record = true;
    }

    fn reset_record(&mut self) {
        self.clear_record();
        self.skip_record = false;
    }

    fn clear_record(&mut self) {
        self.field = Field::Path;
        self.path.clear();
        self.number.clear();
        self.text.clear();
        self.line = 0;
        self.column = 0;
    }
}

fn parse_number(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut value = 0u32;
    for &byte in bytes {
        value = value.checked_mul(10)?.checked_add(u32::from(byte - b'0'))?;
    }
    (value > 0).then_some(value)
}

#[cfg(test)]
mod tests;
