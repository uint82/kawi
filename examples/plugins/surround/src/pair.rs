use crate::delimiter::Family;
use crate::target::{self, LocalLines, Position, Target, TargetError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub family: Family,
    pub open: Position,
    pub close: Position,
}

pub fn find_enclosing(
    lines: &LocalLines<'_>,
    cursor: Position,
) -> Result<Option<Pair>, TargetError> {
    let line = target::validated_line(lines, cursor)?;
    let mut best = None;
    for family in Family::ALL {
        let Some((open, close)) = enclosing_in_family(line, family, cursor.byte_column) else {
            continue;
        };
        let pair = Pair {
            family,
            open: Position::new(cursor.line, open),
            close: Position::new(cursor.line, close),
        };
        if best.is_none_or(|current: Pair| pair.open.byte_column > current.open.byte_column) {
            best = Some(pair);
        }
    }
    Ok(best)
}

pub fn find_adjacent(lines: &LocalLines<'_>, target: Target) -> Result<Option<Pair>, TargetError> {
    let Some(open) = target::previous_scalar_on_line(lines, target.start)? else {
        return Ok(None);
    };
    let Some(family) = Family::ALL
        .into_iter()
        .find(|family| family.open().starts_with(open.value))
    else {
        return Ok(None);
    };
    let Some(close) = target::scalar_at(lines, target.end)? else {
        return Ok(None);
    };
    if !family.close().starts_with(close.value) {
        return Ok(None);
    }
    Ok(Some(Pair {
        family,
        open: open.position,
        close: close.position,
    }))
}

fn enclosing_in_family(line: &str, family: Family, cursor_column: usize) -> Option<(usize, usize)> {
    if family.open() == family.close() {
        enclosing_quote(line, family, cursor_column)
    } else {
        enclosing_bracket(line, family, cursor_column)
    }
}

fn enclosing_quote(line: &str, family: Family, cursor_column: usize) -> Option<(usize, usize)> {
    let token = family.open().chars().next()?;
    let mut open = None;
    for (column, value) in line.char_indices() {
        if value != token {
            continue;
        }
        if family == Family::SINGLE_QUOTES && is_apostrophe(line, column) {
            continue;
        }
        match open.take() {
            Some(open_column) if open_column <= cursor_column && cursor_column <= column => {
                return Some((open_column, column));
            }
            Some(_) => {}
            None => open = Some(column),
        }
    }
    None
}

fn enclosing_bracket(line: &str, family: Family, cursor_column: usize) -> Option<(usize, usize)> {
    let open_token = family.open().chars().next()?;
    let close_token = family.close().chars().next()?;
    let mut stack = Vec::new();
    let mut best = None;
    for (column, value) in line.char_indices() {
        if value == open_token && accepts_open(line, column, family) {
            stack.push(column);
        } else if value == close_token && accepts_close(line, column, family) {
            let Some(open_column) = stack.pop() else {
                continue;
            };
            let encloses = open_column <= cursor_column && cursor_column <= column;
            if encloses && best.is_none_or(|(current, _)| open_column > current) {
                best = Some((open_column, column));
            }
        }
    }
    best
}

fn is_apostrophe(line: &str, column: usize) -> bool {
    let before = line
        .get(..column)
        .and_then(|prefix| prefix.chars().next_back());
    let after = line
        .get(column + 1..)
        .and_then(|suffix| suffix.chars().next());
    matches!((before, after), (Some(left), Some(right))
        if target::is_word_scalar(left) && target::is_word_scalar(right))
}

fn accepts_open(line: &str, column: usize, family: Family) -> bool {
    if family != Family::ANGLES {
        return true;
    }
    line.get(column + 1..)
        .and_then(|suffix| suffix.chars().next())
        .is_some_and(|value| !value.is_whitespace())
}

fn accepts_close(line: &str, column: usize, family: Family) -> bool {
    if family != Family::ANGLES {
        return true;
    }
    line.get(..column)
        .and_then(|prefix| prefix.chars().next_back())
        .is_some_and(|value| !value.is_whitespace() && value != '-' && value != '=')
}

#[cfg(test)]
mod tests;
