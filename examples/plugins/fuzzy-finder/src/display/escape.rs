// Walk backwards in whole escaped pieces: clipping half an escape sequence
// would display a different path than the real one.
pub(super) fn escape_tail(text: &str, max: usize) -> String {
    let mut used = 0usize;
    let mut start = text.len();
    for (index, character) in text.char_indices().rev() {
        let len = escape_piece(character).len();
        if len > max.saturating_sub(used) {
            break;
        }
        used += len;
        start = index;
    }
    let mut output = String::with_capacity(used);
    for character in text[start..].chars() {
        escape_piece(character).push_to(&mut output);
    }
    output
}

pub(super) fn escape_text(text: &str, limit: Option<usize>, marker: &str) -> String {
    let max = match limit {
        Some(limit) => limit,
        None => usize::MAX,
    };
    if max == 0 {
        return String::new();
    }
    let mut output = String::new();
    let mut clipped = false;
    for character in text.chars() {
        let piece = escape_piece(character);
        if output.len().saturating_add(piece.len()) > max {
            clipped = true;
            break;
        }
        piece.push_to(&mut output);
    }
    if clipped {
        let marker = fit_marker(marker, max);
        let prefix_limit = max - marker.len();
        clip_in_place(&mut output, prefix_limit, "");
        output.push_str(marker);
    }
    output
}

fn fit_marker(marker: &str, limit: usize) -> &str {
    let mut end = marker.len().min(limit);
    while end > 0 && !marker.is_char_boundary(end) {
        end -= 1;
    }
    &marker[..end]
}

pub(super) fn clip_in_place(text: &mut String, limit: usize, marker: &str) {
    if text.len() <= limit {
        return;
    }
    let marker = fit_marker(marker, limit);
    let prefix_limit = limit - marker.len();
    let mut end = prefix_limit.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push_str(marker);
}

// Escapes are short ASCII sequences. Fixed buffers avoid one allocation per
// character while scanning a path; String only grows for normal characters.
enum Piece {
    Character(char),
    Ascii { bytes: [u8; 10], len: usize },
}

impl Piece {
    fn len(&self) -> usize {
        match self {
            Self::Character(character) => character.len_utf8(),
            Self::Ascii { len, .. } => *len,
        }
    }

    fn push_to(&self, output: &mut String) {
        match self {
            Self::Character(character) => output.push(*character),
            Self::Ascii { bytes, len } => {
                for &byte in &bytes[..*len] {
                    output.push(char::from(byte));
                }
            }
        }
    }
}

fn escape_piece(character: char) -> Piece {
    if character == '\\' {
        let mut bytes = [0; 10];
        bytes[0] = b'\\';
        bytes[1] = b'\\';
        return Piece::Ascii { bytes, len: 2 };
    }
    if character.is_control() {
        let code = character as u32;
        if code <= 0xFF {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            let mut bytes = [0; 10];
            bytes[0] = b'\\';
            bytes[1] = b'x';
            bytes[2] = HEX[((code >> 4) & 0xF) as usize];
            bytes[3] = HEX[(code & 0xF) as usize];
            return Piece::Ascii { bytes, len: 4 };
        }
        return unicode_escape(character);
    }
    if is_line_separator(character) || is_bidi_control(character) {
        return unicode_escape(character);
    }
    Piece::Character(character)
}

fn unicode_escape(character: char) -> Piece {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let code = character as u32;
    let width = match code {
        0..=0xFFFF => 4,
        0x10000..=0xFFFFF => 5,
        _ => 6,
    };
    let mut bytes = [0; 10];
    bytes[0] = b'\\';
    bytes[1] = b'u';
    bytes[2] = b'{';
    for index in 0..width {
        let shift = 4 * (width - 1 - index);
        bytes[3 + index] = HEX[((code >> shift) & 0xF) as usize];
    }
    bytes[3 + width] = b'}';
    Piece::Ascii {
        bytes,
        len: 4 + width,
    }
}

fn is_line_separator(character: char) -> bool {
    matches!(character, '\u{2028}' | '\u{2029}')
}

fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}
