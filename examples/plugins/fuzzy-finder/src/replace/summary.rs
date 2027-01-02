//! Final message and per-file accounting for a replacement run.
//!
//! Files are independent, so a cancel or stop still includes what already
//! changed. Partial success is reported instead of being collapsed into one
//! error.

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FileFailure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub replacements: usize,
    pub changed_files: Vec<String>,
    pub failures: Vec<FileFailure>,
    pub canceled: bool,
    pub stopped: Option<String>,
    pub progress_warning: Option<String>,
}

impl Summary {
    pub(super) fn record_change(&mut self, path: String, replacements: usize) {
        self.replacements += replacements;
        self.changed_files.push(path);
    }

    pub(super) fn record_failure(&mut self, path: String, reason: String) {
        self.failures.push(FileFailure { path, reason });
    }

    pub fn message(&self) -> String {
        let mut text = String::new();
        if self.canceled {
            text.push_str("Replace canceled");
        } else if let Some(reason) = &self.stopped {
            text.push_str("Replace stopped: ");
            text.push_str(reason);
        } else if self.replacements > 0 || !self.changed_files.is_empty() {
            text.push_str(&format!(
                "Replaced {} in {}",
                count_label(self.replacements, "match", "matches"),
                files_label(self.changed_files.len())
            ));
        } else {
            text.push_str("No matches replaced");
        }
        if (self.canceled || self.stopped.is_some()) && self.replacements > 0 {
            text.push_str(&format!(
                "; replaced {} in {}",
                count_label(self.replacements, "match", "matches"),
                files_label(self.changed_files.len())
            ));
        }
        append_changed_files(&mut text, &self.changed_files);
        append_failures(&mut text, &self.failures);
        if let Some(warning) = &self.progress_warning {
            text.push_str("; ");
            text.push_str(warning);
        }
        text
    }
}

fn append_changed_files(text: &mut String, files: &[String]) {
    if files.is_empty() {
        return;
    }
    text.push_str(": ");
    text.push_str(&files.join(", "));
}

fn append_failures(text: &mut String, failures: &[FileFailure]) {
    if failures.is_empty() {
        return;
    }
    text.push_str("; ");
    text.push_str(&format!("{} failed: ", files_label(failures.len())));
    let details: Vec<String> = failures
        .iter()
        .map(|failure| format!("{} ({})", failure.path, failure.reason))
        .collect();
    text.push_str(&details.join(", "));
}

use super::count_label;

fn files_label(count: usize) -> String {
    count_label(count, "file", "files")
}
