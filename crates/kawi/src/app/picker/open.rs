use anyhow::Result;
use kawi_picker::{PickerKind, PickerRow};

use super::PickerSession;
use crate::app::App;

impl App {
    pub(in crate::app) fn activate_picker_row(
        &mut self,
        session: PickerSession,
        row: PickerRow,
    ) -> Result<bool> {
        let kind = session.picker().kind();
        if kind == PickerKind::GitBranches {
            self.picker = Some(session);
            return self.switch_selected_branch(&row.path);
        }
        if kind == PickerKind::GitLog {
            self.picker = Some(session);
            return self.open_commit_diff(&row.path);
        }
        if kind == PickerKind::GitCommitFiles {
            self.picker = Some(session);
            return self.open_commit_file_diff(&row.path);
        }
        match self.open_picker_row(&row, session.root()) {
            Ok(()) => Ok(false),
            Err(diagnostic) => {
                self.show_diagnostic(diagnostic);
                self.picker = Some(session);
                Ok(false)
            }
        }
    }
}
