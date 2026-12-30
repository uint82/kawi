use std::sync::Arc;

use kawi_plugin_sdk::types::State;

use crate::baseline::BaselineCache;
use crate::diff::split_blob_lines;
use crate::git::command::{self, CommandSpec};
use crate::git::parse::{self, IndexEntry};
use crate::path::{normalize_absolute, strictly_below};

#[derive(Debug)]
pub enum Baseline {
    Tracked(Arc<Vec<String>>),
    Untracked,
}

pub enum Action {
    Run(CommandSpec),
    Clear,
    Ready(Baseline),
}

enum Step {
    Discover { normalized: String },
    Classify { relative: String },
    Untracked { relative: String },
    BlobSize { hash: String },
    Blob { hash: String, expected: usize },
}

pub struct Session {
    buffer: u64,
    revision: u64,
    resolved_path: String,
    step: Step,
}

impl Session {
    pub fn begin(state: &State) -> Result<(Self, CommandSpec), ()> {
        let resolved_path = state.resolved_path.as_deref().ok_or(())?;
        let normalized = normalize_absolute(resolved_path).ok_or(())?;
        let session = Self {
            buffer: state.buffer,
            revision: state.revision,
            resolved_path: resolved_path.to_string(),
            step: Step::Discover { normalized },
        };
        Ok((session, command::rev_parse()))
    }

    pub fn buffer(&self) -> u64 {
        self.buffer
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn matches(&self, state: &State) -> bool {
        self.buffer == state.buffer
            && self.revision == state.revision
            && state.resolved_path.as_deref() == Some(self.resolved_path.as_str())
    }

    pub fn advance(&mut self, stdout: String, cache: &mut BaselineCache) -> Action {
        self.advance_inner(stdout, cache).unwrap_or(Action::Clear)
    }

    fn advance_inner(&mut self, stdout: String, cache: &mut BaselineCache) -> Option<Action> {
        match &self.step {
            Step::Discover { normalized } => {
                let repository = parse::parse_repository(&stdout)?;
                let relative = strictly_below(&repository.root, normalized)?;
                let spec = command::index(&relative)?;
                self.step = Step::Classify { relative };
                Some(Action::Run(spec))
            }
            Step::Classify { relative } => {
                let relative = relative.clone();
                match parse::parse_index(&stdout, &relative)? {
                    IndexEntry::Tracked(hash) => {
                        if let Some(lines) = cache.get(&hash) {
                            return Some(Action::Ready(Baseline::Tracked(lines)));
                        }
                        let spec = command::blob_size(&hash)?;
                        self.step = Step::BlobSize { hash };
                        Some(Action::Run(spec))
                    }
                    IndexEntry::Empty => {
                        let spec = command::untracked(&relative)?;
                        self.step = Step::Untracked { relative };
                        Some(Action::Run(spec))
                    }
                }
            }
            Step::Untracked { relative } => {
                if parse::parse_untracked(&stdout, relative) {
                    Some(Action::Ready(Baseline::Untracked))
                } else {
                    Some(Action::Clear)
                }
            }
            Step::BlobSize { hash } => {
                let hash = hash.clone();
                let expected = parse::parse_blob_size(&stdout)?;
                let spec = command::blob(&hash)?;
                self.step = Step::Blob { hash, expected };
                Some(Action::Run(spec))
            }
            Step::Blob { hash, expected } => {
                let hash = hash.clone();
                let expected = *expected;
                if stdout.len() != expected {
                    return Some(Action::Clear);
                }
                let lines = split_blob_lines(&stdout).ok()?;
                let lines: Vec<String> = lines.into_iter().map(str::to_string).collect();
                if !cache.store(&hash, lines) {
                    return Some(Action::Clear);
                }
                let lines = cache.get(&hash)?;
                Some(Action::Ready(Baseline::Tracked(lines)))
            }
        }
    }
}
