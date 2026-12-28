use std::fmt::Write;

use anyhow::Result;

pub const TARGET: &str = "surroundtarget";
pub const ADDED_PREFIX: &str = "(surroundtarget";
pub const CHANGED_PREFIX: &str = "[surroundtarget";
pub const UPPER_TARGET: &str = "SURROUNDTARGET";
pub const TITLE_TARGET: &str = "Surroundtarget";
pub const TARGET_LEN: usize = TARGET.len();

const BUFFER_LINES: usize = 5_000;
const FILLER_COLUMNS: usize = 128;
const FILLER_PREFIX: &str = "line 00000 ";
const FILLER_PATTERN: &str = "kawi-surround-gate-filler-0123456789-";
// Large enough to expose per-line work while staying far below the 16 MiB reply cap.
const LARGE_LINE_COLUMNS: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workload {
    Normal,
    Visual,
    LargeLine,
}

impl Workload {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Visual, Self::LargeLine];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Visual => "visual",
            Self::LargeLine => "large-line",
        }
    }

    pub fn is_visual(self) -> bool {
        self == Self::Visual
    }

    fn is_large_line(self) -> bool {
        self == Self::LargeLine
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Add,
    Change,
    Delete,
}

impl Operation {
    const CYCLE: [Self; 3] = [Self::Add, Self::Change, Self::Delete];

    pub fn for_sample(index: usize) -> Self {
        Self::CYCLE[index % Self::CYCLE.len()]
    }

    pub fn chord(self) -> &'static [u8] {
        match self {
            Self::Add => b" u(",
            Self::Change => b" U[",
            Self::Delete => b" ud",
        }
    }
}

pub fn fixture_text(workload: Workload) -> Result<String> {
    let capacity = BUFFER_LINES * (FILLER_COLUMNS + 1) + LARGE_LINE_COLUMNS;
    let mut text = String::with_capacity(capacity);
    push_target_line(&mut text, workload.is_large_line());
    push_filler_lines(&mut text)?;
    Ok(text)
}

fn push_target_line(text: &mut String, large_line: bool) {
    text.push_str(TARGET);
    if large_line {
        let remaining = LARGE_LINE_COLUMNS - TARGET.len();
        text.extend(std::iter::repeat_n('x', remaining));
    }
    text.push('\n');
}

fn push_filler_lines(text: &mut String) -> Result<()> {
    let body_columns = FILLER_COLUMNS - FILLER_PREFIX.len();
    let repeat_count = body_columns / FILLER_PATTERN.len() + 1;
    let body = FILLER_PATTERN.repeat(repeat_count);
    let body = &body[..body_columns];
    for row in 1..BUFFER_LINES {
        writeln!(text, "line {row:05} {body}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_repeats_the_same_text() {
        assert_eq!(
            fixture_text(Workload::Normal).unwrap(),
            fixture_text(Workload::Normal).unwrap()
        );
    }

    #[test]
    fn fixture_has_multi_thousand_lines_and_starts_with_target() {
        let text = fixture_text(Workload::Normal).unwrap();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), BUFFER_LINES);
        assert_eq!(lines.first(), Some(&TARGET));
    }

    #[test]
    fn large_line_fixture_starts_with_a_64_kib_line() {
        let text = fixture_text(Workload::LargeLine).unwrap();
        let first = text.lines().next().unwrap();
        assert!(first.starts_with(TARGET));
        assert_eq!(first.len(), LARGE_LINE_COLUMNS);
    }

    #[test]
    fn samples_cycle_add_change_delete() {
        assert_eq!(Operation::for_sample(0), Operation::Add);
        assert_eq!(Operation::for_sample(1), Operation::Change);
        assert_eq!(Operation::for_sample(2), Operation::Delete);
        assert_eq!(Operation::for_sample(3), Operation::Add);
    }
}
