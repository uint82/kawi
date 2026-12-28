mod restore;
#[cfg(test)]
mod tests;

use crate::delimiter::Family;
use crate::pair::{self, Pair};
use crate::target::{self, LocalLines, Position, Selection, Target, TargetError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Visual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add(Family),
    Change(Family),
    Delete,
}

#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub mode: Mode,
    pub cursor: Position,
    pub selection: Option<Selection>,
    pub lines: LocalLines<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit {
    pub start: Position,
    pub end: Position,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reversed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRestore {
    pub start: Position,
    pub end: Position,
    pub direction: Direction,
}

impl SelectionRestore {
    pub fn anchor_head(&self) -> Selection {
        match self.direction {
            Direction::Forward => Selection {
                start: self.start,
                end: self.end,
            },
            Direction::Reversed => Selection {
                start: self.end,
                end: self.start,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restore {
    Cursor(Position),
    Selection(SelectionRestore),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    edits: [Edit; 2],
    restore: Restore,
}

impl Plan {
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    pub const fn restore(&self) -> Restore {
        self.restore
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    Target(TargetError),
    MissingSelection,
    NoPair,
    SameFamily,
    InvalidEdits,
}

impl From<TargetError> for PlanError {
    fn from(error: TargetError) -> Self {
        Self::Target(error)
    }
}

pub fn plan(action: Action, context: &Context<'_>) -> Result<Plan, PlanError> {
    match action {
        Action::Add(family) => plan_add(family, context),
        Action::Change(family) => plan_change(family, context),
        Action::Delete => plan_delete(context),
    }
}

fn plan_add(family: Family, context: &Context<'_>) -> Result<Plan, PlanError> {
    let target = target_for(context)?;
    let edits = add_edits(family, target);
    let restore = match context.mode {
        Mode::Normal => restore::normal_cursor(context.cursor, &edits),
        Mode::Visual => restore::visual(context, target, &edits)?,
    };
    assemble(edits, restore)
}

fn plan_change(family: Family, context: &Context<'_>) -> Result<Plan, PlanError> {
    let (pair, target) = locate_pair(context)?;
    if pair.family == family {
        return Err(PlanError::SameFamily);
    }
    let edits = pair_edits(pair, family.open(), family.close());
    let restore = match context.mode {
        Mode::Normal => restore::normal_cursor(context.cursor, &edits),
        Mode::Visual => {
            restore::visual(context, target.ok_or(PlanError::MissingSelection)?, &edits)?
        }
    };
    assemble(edits, restore)
}

fn plan_delete(context: &Context<'_>) -> Result<Plan, PlanError> {
    let (pair, target) = locate_pair(context)?;
    let edits = pair_edits(pair, "", "");
    let restore = match context.mode {
        Mode::Normal => Restore::Cursor(restore::cursor_after_delete(
            &context.lines,
            context.cursor,
            pair,
        )?),
        Mode::Visual => {
            restore::visual(context, target.ok_or(PlanError::MissingSelection)?, &edits)?
        }
    };
    assemble(edits, restore)
}

fn target_for(context: &Context<'_>) -> Result<Target, PlanError> {
    match context.mode {
        Mode::Normal => Ok(target::word_target(&context.lines, context.cursor)?),
        Mode::Visual => visual_target(context),
    }
}

fn visual_target(context: &Context<'_>) -> Result<Target, PlanError> {
    let selection = context.selection.ok_or(PlanError::MissingSelection)?;
    Ok(target::visual_target(&context.lines, selection)?)
}

fn locate_pair(context: &Context<'_>) -> Result<(Pair, Option<Target>), PlanError> {
    if context.mode == Mode::Normal {
        let pair =
            pair::find_enclosing(&context.lines, context.cursor)?.ok_or(PlanError::NoPair)?;
        return Ok((pair, None));
    }
    let target = visual_target(context)?;
    let pair = pair::find_adjacent(&context.lines, target)?.ok_or(PlanError::NoPair)?;
    Ok((pair, Some(target)))
}

fn add_edits(family: Family, target: Target) -> [Edit; 2] {
    [
        Edit {
            start: target.start,
            end: target.start,
            text: family.open(),
        },
        Edit {
            start: target.end,
            end: target.end,
            text: family.close(),
        },
    ]
}

fn pair_edits(pair: Pair, open: &'static str, close: &'static str) -> [Edit; 2] {
    [
        Edit {
            start: pair.open,
            end: token_end(pair.open, pair.family.open()),
            text: open,
        },
        Edit {
            start: pair.close,
            end: token_end(pair.close, pair.family.close()),
            text: close,
        },
    ]
}

fn token_end(position: Position, token: &str) -> Position {
    Position::new(position.line, position.byte_column + token.len())
}

fn assemble(edits: [Edit; 2], restore: Restore) -> Result<Plan, PlanError> {
    let [first, second] = edits;
    if first.start > first.end || second.start > second.end || first.end > second.start {
        return Err(PlanError::InvalidEdits);
    }
    Ok(Plan { edits, restore })
}
