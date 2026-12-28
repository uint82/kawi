use std::num::NonZeroU16;
use std::time::Instant;

pub const SYNC_END: &[u8] = b"\x1b[?2026l";
pub const TERMINAL_ROWS: u16 = 40;
pub const TERMINAL_COLS: u16 = 160;

const PAGER_PROMPT: &str = "Press ENTER or type command to continue";
const NORMAL_MODE: &str = "NORMAL";
const INSERT_MODE: &str = "INSERT";
const VISUAL_MODE: &str = "VISUAL";
const PLUGIN_NAME_FIELD: std::ops::Range<usize> = 0..16;
const PLUGIN_STATUS_FIELD: std::ops::Range<usize> = 48..88;
const RESULT_DIRECTORY: &str = "group-";
const RESULT_EXTENSION: &str = ".txt";
const STATUS_SEPARATOR: &str = " | ";

#[derive(Clone, Debug)]
pub struct Frame {
    pub at: Instant,
    pub lines: Vec<String>,
    pub cursor: (u16, u16),
}

impl Frame {
    pub fn screen_text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn contains(&self, needle: &str) -> bool {
        self.lines.iter().any(|line| line.contains(needle))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    pub title: String,
    pub status: String,
    pub rows: Vec<String>,
    pub has_result: bool,
}

impl Overlay {
    pub fn is_complete(&self) -> bool {
        self.status_parts().any(|part| part == "complete")
    }

    pub fn is_partial(&self) -> bool {
        self.status_parts().any(|part| part == "partial")
    }

    pub fn matches_count(&self) -> Option<usize> {
        self.status_parts()
            .next()?
            .strip_suffix(" matches")?
            .parse()
            .ok()
    }

    pub fn position(&self) -> Option<&str> {
        self.status_parts().nth(1)
    }

    fn status_parts(&self) -> impl Iterator<Item = &str> {
        self.status.split(STATUS_SEPARATOR)
    }
}

pub fn overlay(frame: &Frame) -> Option<Overlay> {
    let top = frame
        .lines
        .iter()
        .position(|line| line.contains('╭') && line.contains('╮'))?;
    let bottom = frame
        .lines
        .iter()
        .enumerate()
        .skip(top + 1)
        .find(|(_, line)| line.contains('╰') && line.contains('╯'))
        .map(|(index, _)| index)?;
    let rows = frame.lines[top + 1..bottom]
        .iter()
        .map(|line| interior(line))
        .collect::<Vec<_>>();
    let has_result = rows
        .iter()
        .any(|row| row.contains(RESULT_DIRECTORY) && row.contains(RESULT_EXTENSION));
    Some(Overlay {
        title: border_caption(&frame.lines[top], '╭', '╮').unwrap_or_default(),
        status: border_caption(&frame.lines[bottom], '╰', '╯').unwrap_or_default(),
        rows,
        has_result,
    })
}

pub fn has_pager(frame: &Frame) -> bool {
    frame.contains(PAGER_PROMPT)
}

pub fn has_normal_mode(frame: &Frame) -> bool {
    frame.contains(NORMAL_MODE)
}

pub fn has_insert_mode(frame: &Frame) -> bool {
    frame.contains(INSERT_MODE)
}

pub fn has_visual_mode(frame: &Frame) -> bool {
    frame.contains(VISUAL_MODE)
}

pub fn plugin_status<'a>(frame: &'a Frame, plugin: &str) -> Option<&'a str> {
    for line in &frame.lines {
        let Some(name) = line.get(PLUGIN_NAME_FIELD.clone()) else {
            continue;
        };
        if name.trim_end() != plugin {
            continue;
        }
        return line.get(PLUGIN_STATUS_FIELD.clone()).map(str::trim);
    }
    None
}

pub struct ScreenReader {
    parser: vt100::Parser,
    cols: u16,
    pending: Vec<u8>,
}

impl ScreenReader {
    pub fn new(rows: u16, cols: u16) -> Self {
        Self {
            parser: vt100::Parser::new(non_zero(rows), non_zero(cols), 0),
            cols,
            pending: Vec::new(),
        }
    }

    pub fn feed(&mut self, chunk: &[u8], at: Instant) -> Vec<Frame> {
        self.pending.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(position) = find_sync_end(&self.pending) {
            let end = position + SYNC_END.len();
            self.parser.process(&self.pending[..end]);
            self.pending.drain(..end);
            frames.push(self.snapshot(at));
        }
        let keep = SYNC_END.len().saturating_sub(1);
        if self.pending.len() > keep {
            let split = self.pending.len() - keep;
            self.parser.process(&self.pending[..split]);
            self.pending.drain(..split);
        }
        frames
    }

    fn snapshot(&self, at: Instant) -> Frame {
        let screen = self.parser.screen();
        Frame {
            at,
            lines: screen.rows(0, self.cols).collect(),
            cursor: screen.cursor_position(),
        }
    }
}

fn find_sync_end(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(SYNC_END.len())
        .position(|window| window == SYNC_END)
}

fn border_caption(line: &str, open: char, close: char) -> Option<String> {
    let start = line.find(open)?;
    let end = line.rfind(close)?;
    if end <= start {
        return None;
    }
    let inner = &line[start + open.len_utf8()..end];
    let body = inner.strip_prefix('─')?.strip_prefix(' ')?;
    Some(body.trim_end_matches('─').trim_end_matches(' ').to_string())
}

fn interior(line: &str) -> String {
    let Some(start) = line.find('│') else {
        return line.to_string();
    };
    let Some(end) = line.rfind('│') else {
        return line.to_string();
    };
    if end <= start {
        return line.to_string();
    }
    line[start + '│'.len_utf8()..end].to_string()
}

fn non_zero(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap_or(NonZeroU16::MIN)
}
