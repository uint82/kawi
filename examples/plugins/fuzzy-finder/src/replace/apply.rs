//! Apply a replacement plan one file at a time.
//!
//! Each file is reopened and read again, then updated with one revision-bound
//! edit batch. Files are independent, so a stale or denied file is recorded in
//! the summary and the next file still gets a chance.

use kawi_plugin_sdk::{editor_buffers, editor_buffers_write, ui_progress};

use crate::replace::targets::{build_line_edits, FileTarget};
use crate::replace::ReplacementPlan;
use crate::target;

use super::summary::Summary;

const PROGRESS_TITLE: &str = "Replace";

struct Snapshot {
    buffer: u64,
    revision: u64,
    lines: Vec<String>,
}

pub(super) fn apply_plan(plan: &ReplacementPlan) -> Result<Summary, String> {
    let progress = ui_progress::start(PROGRESS_TITLE, None, Some(0.0))
        .map_err(|error| format!("progress failed: {}", error.message))?;
    let mut summary = Summary::default();
    let total = plan.files().len();
    for (index, file) in plan.files().iter().enumerate() {
        // Check cancellation before opening the next file. Edits already
        // applied stay applied, which is why the summary counts them.
        let message = format!("{} ({}/{})", file.path, index + 1, total);
        let fraction = index as f32 / total as f32;
        match ui_progress::update(progress, Some(&message), Some(fraction)) {
            Ok(true) => {
                summary.canceled = true;
                break;
            }
            Ok(false) => {}
            Err(error) => {
                summary.stopped = Some(format!("progress failed: {}", error.message));
                break;
            }
        }
        match apply_file(plan, file) {
            Ok(replacements) => summary.record_change(file.path.clone(), replacements),
            Err(reason) => summary.record_failure(file.path.clone(), reason),
        }
    }
    if let Err(error) = ui_progress::finish(progress) {
        summary.progress_warning = Some(format!("progress failed: {}", error.message));
    }
    Ok(summary)
}

/// Read the target lines, build all edits, and apply one batch for the file.
fn apply_file(plan: &ReplacementPlan, file: &FileTarget) -> Result<usize, String> {
    let snapshot = read_snapshot(file)?;
    let mut edits = Vec::new();
    for (target, current) in file.lines.iter().zip(&snapshot.lines) {
        let line_edits = build_line_edits(
            target,
            current,
            plan.query(),
            plan.replacement(),
            plan.scope(),
        )
        .map_err(str::to_string)?;
        edits.extend(line_edits);
    }
    if edits.is_empty() {
        return Err("match changed".to_string());
    }
    let replacements = edits.len();
    editor_buffers_write::apply_edit(snapshot.buffer, snapshot.revision, &edits)
        .map_err(|error| format!("apply failed: {}", error.message))?;
    Ok(replacements)
}

/// Read target lines from one revision without fetching the whole file.
///
/// Files can have matches thousands of lines apart, so each reported line is
/// fetched alone. Every response must stay on the opened revision; mixing two
/// versions would produce edits at coordinates that no longer mean the same.
fn read_snapshot(file: &FileTarget) -> Result<Snapshot, String> {
    let opened = editor_buffers_write::open(&target::open_path(&file.path))
        .map_err(|error| format!("open failed: {}", error.message))?;
    let mut lines = Vec::with_capacity(file.lines.len());
    for target in &file.lines {
        let start_line = target
            .line
            .checked_sub(1)
            .ok_or_else(|| "line unavailable".to_string())?;
        let range = editor_buffers::get_lines(opened.buffer, start_line, 1)
            .map_err(|error| format!("read failed: {}", error.message))?;
        if range.buffer != opened.buffer || range.revision != opened.revision {
            return Err("file changed while reading".to_string());
        }
        if range.start_line != start_line {
            return Err("line unavailable".to_string());
        }
        let current = range
            .lines
            .first()
            .ok_or_else(|| "line unavailable".to_string())?;
        lines.push(current.clone());
    }
    Ok(Snapshot {
        buffer: opened.buffer,
        revision: opened.revision,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::Summary;
    use crate::replace::summary::FileFailure;

    fn summary(replacements: usize, changed_files: &[&str]) -> Summary {
        Summary {
            replacements,
            changed_files: changed_files.iter().map(|path| path.to_string()).collect(),
            ..Summary::default()
        }
    }

    #[test]
    fn summary_lists_changed_files_and_failures() {
        let mut result = summary(2, &["src/a.rs"]);
        result.record_failure("src/b.rs".to_string(), "apply failed".to_string());
        assert_eq!(
            result.message(),
            "Replaced 2 matches in 1 file: src/a.rs; 1 file failed: src/b.rs (apply failed)"
        );
    }

    #[test]
    fn summary_reports_cancellation_with_failures() {
        let mut result = summary(0, &[]);
        result.canceled = true;
        result.record_failure("src/b.rs".to_string(), "match changed".to_string());
        assert_eq!(
            result.message(),
            "Replace canceled; 1 file failed: src/b.rs (match changed)"
        );
    }

    #[test]
    fn summary_reports_stop_reason_with_failures() {
        let mut result = summary(0, &[]);
        result.stopped = Some("progress failed".to_string());
        result.record_failure("src/b.rs".to_string(), "match changed".to_string());
        assert_eq!(
            result.message(),
            "Replace stopped: progress failed; 1 file failed: src/b.rs (match changed)"
        );
    }

    #[test]
    fn summary_keeps_changes_made_before_a_stop() {
        let result = Summary {
            stopped: Some("progress failed".to_string()),
            ..summary(1, &["src/a.rs"])
        };
        assert_eq!(
            result.message(),
            "Replace stopped: progress failed; replaced 1 match in 1 file: src/a.rs"
        );
    }

    #[test]
    fn summary_reports_cancellation_without_changes() {
        assert_eq!(
            Summary {
                canceled: true,
                ..Summary::default()
            }
            .message(),
            "Replace canceled"
        );
    }

    #[test]
    fn summary_reports_no_changes_by_default() {
        assert_eq!(Summary::default().message(), "No matches replaced");
    }

    #[test]
    fn summary_reports_failures_without_changes() {
        let result = Summary {
            failures: vec![FileFailure {
                path: "a".to_string(),
                reason: "forbidden".to_string(),
            }],
            ..Summary::default()
        };
        assert_eq!(
            result.message(),
            "No matches replaced; 1 file failed: a (forbidden)"
        );
    }
}
