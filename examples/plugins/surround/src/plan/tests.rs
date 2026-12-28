use super::{assemble, plan, Action, Context, Edit, Mode, Plan, PlanError, Restore};
use crate::delimiter::Family;
use crate::target::{LocalLines, Position, Selection, TargetError};

mod restore;

fn plan_normal(texts: &[&str], cursor: (usize, usize), action: Action) -> Result<Plan, PlanError> {
    let lines: Vec<String> = texts.iter().map(|text| (*text).to_string()).collect();
    let context = Context {
        mode: Mode::Normal,
        cursor: Position::new(cursor.0, cursor.1),
        selection: None,
        lines: LocalLines::new(&lines, 0),
    };
    plan(action, &context)
}

struct VisualCase<'a> {
    texts: &'a [&'a str],
    selection: ((usize, usize), (usize, usize)),
    cursor: (usize, usize),
    action: Action,
}

fn plan_visual(case: VisualCase<'_>) -> Result<Plan, PlanError> {
    let lines: Vec<String> = case.texts.iter().map(|text| (*text).to_string()).collect();
    let ((start_line, start_column), (end_line, end_column)) = case.selection;
    let context = Context {
        mode: Mode::Visual,
        cursor: Position::new(case.cursor.0, case.cursor.1),
        selection: Some(Selection {
            start: Position::new(start_line, start_column),
            end: Position::new(end_line, end_column),
        }),
        lines: LocalLines::new(&lines, 0),
    };
    plan(case.action, &context)
}

fn applied(texts: &[&str], plan: &Plan) -> Vec<String> {
    let mut lines: Vec<String> = texts.iter().map(|text| (*text).to_string()).collect();
    let mut edits: Vec<Edit> = plan.edits().to_vec();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.start));
    for edit in edits {
        let line = &mut lines[edit.start.line];
        line.replace_range(edit.start.byte_column..edit.end.byte_column, edit.text);
    }
    lines
}

fn edit(start: usize, end: usize, text: &'static str) -> Edit {
    Edit {
        start: Position::new(0, start),
        end: Position::new(0, end),
        text,
    }
}

#[test]
fn adds_delimiters_around_a_normal_word() {
    let plan = plan_normal(&["say hello now"], (0, 5), Action::Add(Family::PARENS)).unwrap();
    assert_eq!(applied(&["say hello now"], &plan), ["say (hello) now"]);
}

#[test]
fn adds_delimiters_around_a_one_scalar_target() {
    let plan = plan_normal(&["a"], (0, 0), Action::Add(Family::BRACKETS)).unwrap();
    assert_eq!(applied(&["a"], &plan), ["[a]"]);
}

#[test]
fn adds_delimiters_around_a_multibyte_target() {
    let plan = plan_normal(&["café"], (0, 3), Action::Add(Family::PARENS)).unwrap();
    assert_eq!(applied(&["café"], &plan), ["(café)"]);
}

#[test]
fn changes_a_normal_pair_between_families() {
    let plan = plan_normal(&["say (hi) now"], (0, 6), Action::Change(Family::BRACKETS)).unwrap();
    assert_eq!(applied(&["say (hi) now"], &plan), ["say [hi] now"]);
}

#[test]
fn deletes_a_normal_pair() {
    let plan = plan_normal(&["say (hi) now"], (0, 6), Action::Delete).unwrap();
    assert_eq!(applied(&["say (hi) now"], &plan), ["say hi now"]);
}

#[test]
fn rejects_changing_a_normal_pair_to_its_own_family() {
    assert_eq!(
        plan_normal(&["(hi)"], (0, 1), Action::Change(Family::PARENS)),
        Err(PlanError::SameFamily)
    );
}

#[test]
fn rejects_changing_a_visual_pair_to_its_own_family() {
    assert_eq!(
        plan_visual(VisualCase {
            texts: &["(hi)"],
            selection: ((0, 1), (0, 2)),
            cursor: (0, 2),
            action: Action::Change(Family::PARENS),
        }),
        Err(PlanError::SameFamily)
    );
}

#[test]
fn adds_delimiters_around_a_multiline_visual_target() {
    let plan = plan_visual(VisualCase {
        texts: &["one", "two"],
        selection: ((0, 0), (1, 2)),
        cursor: (1, 2),
        action: Action::Add(Family::BRACES),
    })
    .unwrap();
    assert_eq!(applied(&["one", "two"], &plan), ["{one", "two}"]);
}

#[test]
fn adds_delimiters_around_a_multibyte_visual_target() {
    let plan = plan_visual(VisualCase {
        texts: &["aéb"],
        selection: ((0, 1), (0, 1)),
        cursor: (0, 1),
        action: Action::Add(Family::PARENS),
    })
    .unwrap();
    assert_eq!(applied(&["aéb"], &plan), ["a(é)b"]);
}

#[test]
fn changes_and_deletes_a_visual_pair() {
    let changed = plan_visual(VisualCase {
        texts: &["say (hi) now"],
        selection: ((0, 5), (0, 6)),
        cursor: (0, 6),
        action: Action::Change(Family::BRACKETS),
    })
    .unwrap();
    assert_eq!(applied(&["say (hi) now"], &changed), ["say [hi] now"]);
    let deleted = plan_visual(VisualCase {
        texts: &["say (hi) now"],
        selection: ((0, 5), (0, 6)),
        cursor: (0, 6),
        action: Action::Delete,
    })
    .unwrap();
    assert_eq!(applied(&["say (hi) now"], &deleted), ["say hi now"]);
}

#[test]
fn deletes_an_empty_pair() {
    let plan = plan_normal(&["a()b"], (0, 1), Action::Delete).unwrap();
    assert_eq!(applied(&["a()b"], &plan), ["ab"]);
}

#[test]
fn rejects_missing_normal_targets_and_pairs() {
    assert_eq!(
        plan_normal(&[" - "], (0, 1), Action::Add(Family::PARENS)),
        Err(PlanError::Target(TargetError::NoWord))
    );
    assert_eq!(
        plan_normal(&["plain"], (0, 2), Action::Delete),
        Err(PlanError::NoPair)
    );
}

#[test]
fn rejects_visual_empty_target_and_missing_pair() {
    assert_eq!(
        plan_visual(VisualCase {
            texts: &["(hi)"],
            selection: ((0, 4), (0, 4)),
            cursor: (0, 4),
            action: Action::Add(Family::PARENS),
        }),
        Err(PlanError::Target(TargetError::EmptySelection))
    );
    assert_eq!(
        plan_visual(VisualCase {
            texts: &["plain"],
            selection: ((0, 1), (0, 2)),
            cursor: (0, 2),
            action: Action::Delete,
        }),
        Err(PlanError::NoPair)
    );
}

#[test]
fn rejects_missing_visual_selection() {
    let lines = vec!["(hi)".to_string()];
    let context = Context {
        mode: Mode::Visual,
        cursor: Position::new(0, 2),
        selection: None,
        lines: LocalLines::new(&lines, 0),
    };
    assert_eq!(
        plan(Action::Add(Family::PARENS), &context),
        Err(PlanError::MissingSelection)
    );
}

#[test]
fn emits_edits_in_text_order() {
    let added = plan_normal(&["abc"], (0, 1), Action::Add(Family::PARENS)).unwrap();
    assert_eq!(added.edits().len(), 2);
    assert_eq!(added.edits()[0].start, Position::new(0, 0));
    assert_eq!(added.edits()[1].start, Position::new(0, 3));
    let deleted = plan_normal(&[" (x) "], (0, 2), Action::Delete).unwrap();
    assert_eq!(deleted.edits()[0].start, Position::new(0, 1));
    assert_eq!(deleted.edits()[1].start, Position::new(0, 3));
    for plan in [&added, &deleted] {
        let edits = plan.edits();
        assert!(edits[0].end <= edits[1].start);
    }
}

#[test]
fn rejects_reversed_and_overlapping_edits_before_planning() {
    let restore = Restore::Cursor(Position::new(0, 0));
    let earlier = edit(1, 2, "");
    let later = edit(3, 4, "");
    assert_eq!(
        assemble([later, earlier], restore),
        Err(PlanError::InvalidEdits)
    );
    let overlapping = edit(1, 4, "");
    assert_eq!(
        assemble([overlapping, later], restore),
        Err(PlanError::InvalidEdits)
    );
    let backward_range = edit(2, 1, "");
    assert_eq!(
        assemble([backward_range, later], restore),
        Err(PlanError::InvalidEdits)
    );
}
