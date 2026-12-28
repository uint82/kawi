#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub byte_column: usize,
}

impl Position {
    pub const fn new(line: usize, byte_column: usize) -> Self {
        Self { line, byte_column }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Copy)]
pub struct LocalLines<'a> {
    lines: &'a [String],
    first_line: usize,
    sparse: Option<&'a [(usize, String)]>,
}

impl<'a> LocalLines<'a> {
    pub const fn new(lines: &'a [String], first_line: usize) -> Self {
        Self {
            lines,
            first_line,
            sparse: None,
        }
    }

    pub fn from_sorted_rows(rows: &'a [(usize, String)]) -> Self {
        Self {
            lines: &[],
            first_line: 0,
            sparse: Some(rows),
        }
    }

    pub fn line(&self, line: usize) -> Option<&'a str> {
        if let Some(rows) = self.sparse {
            let index = rows.binary_search_by_key(&line, |(row, _)| *row).ok()?;
            return Some(rows[index].1.as_str());
        }
        line.checked_sub(self.first_line)
            .and_then(|index| self.lines.get(index))
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scalar {
    pub value: char,
    pub position: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetError {
    MissingLine,
    InvalidPosition,
    ReversedSelection,
    EmptySelection,
    NoWord,
}

pub fn word_target(lines: &LocalLines<'_>, cursor: Position) -> Result<Target, TargetError> {
    let line = validated_line(lines, cursor)?;
    let tail = line
        .get(cursor.byte_column..)
        .ok_or(TargetError::InvalidPosition)?;
    let Some(first) = tail.chars().next() else {
        return Err(TargetError::NoWord);
    };
    if !is_word_scalar(first) {
        return Err(TargetError::NoWord);
    }
    let prefix = line
        .get(..cursor.byte_column)
        .ok_or(TargetError::InvalidPosition)?;
    Ok(Target {
        start: Position::new(cursor.line, word_start(prefix, cursor.byte_column)),
        end: Position::new(cursor.line, word_end(tail, cursor.byte_column)),
    })
}

fn word_start(prefix: &str, cursor: usize) -> usize {
    prefix
        .char_indices()
        .rev()
        .take_while(|(_, value)| is_word_scalar(*value))
        .last()
        .map_or(cursor, |(index, _)| index)
}

fn word_end(tail: &str, cursor: usize) -> usize {
    tail.char_indices()
        .take_while(|(_, value)| is_word_scalar(*value))
        .fold(cursor, |_, (index, value)| {
            cursor + index + value.len_utf8()
        })
}

pub fn visual_target(lines: &LocalLines<'_>, selection: Selection) -> Result<Target, TargetError> {
    validated_line(lines, selection.start)?;
    let end_line = validated_line(lines, selection.end)?;
    if selection.start > selection.end {
        return Err(TargetError::ReversedSelection);
    }
    let exclusive_end = if selection.end.byte_column < end_line.len() {
        let scalar = scalar_at(lines, selection.end)?.ok_or(TargetError::InvalidPosition)?;
        selection.end.byte_column + scalar.value.len_utf8()
    } else {
        selection.end.byte_column
    };
    let end = Position::new(selection.end.line, exclusive_end);
    if selection.start >= end {
        return Err(TargetError::EmptySelection);
    }
    Ok(Target {
        start: selection.start,
        end,
    })
}

pub fn last_scalar(lines: &LocalLines<'_>, target: Target) -> Result<Position, TargetError> {
    validated_line(lines, target.start)?;
    validated_line(lines, target.end)?;
    if target.start == target.end {
        return Err(TargetError::EmptySelection);
    }
    if target.start > target.end {
        return Err(TargetError::ReversedSelection);
    }
    if target.end.byte_column > 0 {
        let scalar =
            previous_scalar_on_line(lines, target.end)?.ok_or(TargetError::InvalidPosition)?;
        return Ok(scalar.position);
    }
    let line = target
        .end
        .line
        .checked_sub(1)
        .ok_or(TargetError::InvalidPosition)?;
    let content = lines.line(line).ok_or(TargetError::MissingLine)?;
    Ok(Position::new(line, content.len()))
}

pub fn scalar_at(
    lines: &LocalLines<'_>,
    position: Position,
) -> Result<Option<Scalar>, TargetError> {
    let line = validated_line(lines, position)?;
    let value = line
        .get(position.byte_column..)
        .and_then(|tail| tail.chars().next());
    Ok(value.map(|value| Scalar { value, position }))
}

pub fn previous_scalar_on_line(
    lines: &LocalLines<'_>,
    position: Position,
) -> Result<Option<Scalar>, TargetError> {
    let line = validated_line(lines, position)?;
    if position.byte_column == 0 {
        return Ok(None);
    }
    let prefix = line
        .get(..position.byte_column)
        .ok_or(TargetError::InvalidPosition)?;
    let value = prefix
        .chars()
        .next_back()
        .ok_or(TargetError::InvalidPosition)?;
    Ok(Some(Scalar {
        value,
        position: Position::new(position.line, position.byte_column - value.len_utf8()),
    }))
}

pub fn is_word_scalar(value: char) -> bool {
    value.is_alphanumeric() || value == '_'
}

pub(crate) fn validated_line<'a>(
    lines: &LocalLines<'a>,
    position: Position,
) -> Result<&'a str, TargetError> {
    let line = lines.line(position.line).ok_or(TargetError::MissingLine)?;
    if position.byte_column > line.len() || !line.is_char_boundary(position.byte_column) {
        return Err(TargetError::InvalidPosition);
    }
    Ok(line)
}

#[cfg(test)]
mod tests;
