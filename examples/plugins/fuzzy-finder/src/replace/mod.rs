//! Replacement planning and prompts for grep results.
//!
//! A plan records only the rows the user selected. Every target is checked
//! against freshly read text in `apply`, so stale search output fails closed
//! instead of overwriting newer edits.

mod apply;
mod summary;
mod targets;

use std::future::Future;
use std::pin::Pin;

use kawi_plugin_sdk::ui_prompt;

use crate::grep::AcceptedMatch;
pub(crate) use targets::ReplaceScope;
use targets::{group_targets, FileTarget};

const INPUT_TITLE: &str = "Replace with";
const INPUT_PLACEHOLDER: &str = "replacement";
const MAX_REPLACEMENT_CHARS: u32 = 1024;
const CONFIRM_TITLE: &str = "Replace all matches";

pub(crate) type ReplaceFuture = Pin<Box<dyn Future<Output = String>>>;

pub(crate) struct ReplacementPlan {
    scope: ReplaceScope,
    query: String,
    replacement: String,
    files: Vec<FileTarget>,
    target_count: usize,
}

impl ReplacementPlan {
    pub(crate) fn new(scope: ReplaceScope, query: String, targets: Vec<AcceptedMatch>) -> Self {
        let files = group_targets(targets);
        let target_count = files
            .iter()
            .flat_map(|file| &file.lines)
            .map(|line| line.columns.len())
            .sum();
        Self {
            scope,
            query,
            replacement: String::new(),
            target_count,
            files,
        }
    }

    fn set_replacement(&mut self, replacement: String) {
        self.replacement = replacement;
    }

    fn scope(&self) -> ReplaceScope {
        self.scope
    }

    fn query(&self) -> &str {
        &self.query
    }

    fn replacement(&self) -> &str {
        &self.replacement
    }

    fn files(&self) -> &[FileTarget] {
        &self.files
    }

    fn confirm_message(&self) -> String {
        format!(
            "Replace {} across {}?",
            count_label(self.target_count, "match", "matches"),
            count_label(self.files.len(), "file", "files")
        )
    }
}

pub(crate) async fn run_replacement(mut plan: ReplacementPlan) -> String {
    let replacement = match ui_prompt::input(
        INPUT_TITLE.to_string(),
        Some(INPUT_PLACEHOLDER.to_string()),
        None,
        Some(MAX_REPLACEMENT_CHARS),
    )
    .await
    {
        Ok(ui_prompt::PromptOutcome::Text(text)) => text,
        Ok(ui_prompt::PromptOutcome::Canceled) => return String::new(),
        Ok(_) => return "Replace failed: unexpected prompt outcome".to_string(),
        Err(error) => return format!("Replace failed: {}", error.message),
    };
    plan.set_replacement(replacement);
    if plan.scope() == ReplaceScope::All {
        match ui_prompt::confirm(CONFIRM_TITLE.to_string(), Some(plan.confirm_message())).await {
            Ok(ui_prompt::PromptOutcome::Confirmed(true)) => {}
            Ok(ui_prompt::PromptOutcome::Canceled)
            | Ok(ui_prompt::PromptOutcome::Confirmed(false)) => return String::new(),
            Ok(_) => return "Replace failed: unexpected prompt outcome".to_string(),
            Err(error) => return format!("Replace failed: {}", error.message),
        }
    }
    match apply::apply_plan(&plan) {
        Ok(summary) => summary.message(),
        Err(reason) => format!("Replace failed: {reason}"),
    }
}

pub(crate) fn count_label(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}
