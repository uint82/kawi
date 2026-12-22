use super::diagnostics::convert_diagnostics;
use super::workspace_diagnostics_state::PendingWorkspace;
pub(super) use super::workspace_diagnostics_state::WorkspaceDiagnostics;
use super::*;
use crate::protocol::{Message, RequestId, ResponseError};
use crate::workspace::{self, file_uri, path_from_uri};
use lsp_types::{
    PartialResultParams, PositionEncodingKind, PreviousResultId, WorkDoneProgressParams,
    WorkspaceDiagnosticParams, WorkspaceDiagnosticReportResult, WorkspaceDocumentDiagnosticReport,
};
use serde_json::Value;

impl Manager {
    pub(super) fn request_workspace_diagnostics(&mut self) {
        let targets: Vec<(ClientKey, Option<String>)> = self
            .clients
            .iter()
            .filter(|(_, client)| client.status == ServerState::Ready)
            .flat_map(|(key, client)| {
                client
                    .workspace_providers()
                    .into_iter()
                    .map(|identifier| (key.clone(), identifier))
            })
            .collect();
        for (key, identifier) in targets {
            self.start_workspace_diagnostics(&key, identifier);
        }
    }

    pub(super) fn reset_client_workspace_diagnostics(&mut self, key: &ClientKey) {
        let (pending, active) = self.workspace_diagnostics.forget_client(key);
        for id in pending {
            self.cancel_workspace_request(key, &id);
        }
        for _ in 0..active {
            self.finish_workspace_diagnostics(key);
        }
    }

    fn start_workspace_diagnostics(&mut self, key: &ClientKey, identifier: Option<String>) {
        let provider = (key.clone(), identifier.clone());
        if let Some(previous) = self.workspace_diagnostics.latest.remove(&provider) {
            if self
                .workspace_diagnostics
                .pending
                .remove(&previous)
                .is_some()
            {
                self.cancel_workspace_request(key, &previous);
            }
        }
        let previous_result_ids = self
            .workspace_diagnostics
            .result_ids
            .iter()
            .filter(|((client, candidate, _), _)| client == key && candidate == &identifier)
            .filter_map(|((_, _, path), value)| {
                file_uri(path).ok().map(|uri| PreviousResultId {
                    uri,
                    value: value.clone(),
                })
            })
            .collect();
        let params = WorkspaceDiagnosticParams {
            identifier: identifier.clone(),
            previous_result_ids,
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        };
        let Some(params) = to_params(params) else {
            return;
        };
        let id = self.request_id();
        self.workspace_diagnostics.pending.insert(
            id.clone(),
            PendingWorkspace {
                key: key.clone(),
                identifier: identifier.clone(),
            },
        );
        self.workspace_diagnostics
            .latest
            .insert(provider.clone(), id.clone());
        self.emit(LspEvent::WorkspaceDiagnostics(WorkspaceDiagnosticEvent {
            server: key.server.clone(),
            state: WorkspaceDiagnosticState::Started,
        }));
        let sent = self.clients.get(key).is_some_and(|client| {
            client.client.send(Message::request(
                id.clone(),
                "workspace/diagnostic",
                Some(params),
            ))
        });
        if !sent {
            self.workspace_diagnostics.pending.remove(&id);
            self.workspace_diagnostics.latest.remove(&provider);
            self.finish_workspace_diagnostics(key);
        }
    }

    fn cancel_workspace_request(&self, key: &ClientKey, id: &RequestId) {
        if let Some(client) = self.clients.get(key) {
            client.client.send(Message::notification(
                "$/cancelRequest",
                Some(serde_json::json!({"id": id.to_value()})),
            ));
        }
    }

    pub(super) fn handle_workspace_diagnostic_response(
        &mut self,
        key: ClientKey,
        id: RequestId,
        result: std::result::Result<Value, ResponseError>,
    ) {
        let Some(pending) = self.workspace_diagnostics.pending.remove(&id) else {
            return;
        };
        if pending.key != key {
            return;
        }
        let provider = (key.clone(), pending.identifier.clone());
        if self.workspace_diagnostics.latest.get(&provider) != Some(&id) {
            return;
        }
        self.workspace_diagnostics.latest.remove(&provider);
        let report = match result {
            Ok(value) => value,
            Err(error) => {
                self.emit(LspEvent::Log {
                    server: key.server.clone(),
                    message: format!(
                        "workspace diagnostic pull failed: {}",
                        one_line_message(&error.message)
                    ),
                });
                self.finish_workspace_diagnostics(&key);
                return;
            }
        };
        let report = match serde_json::from_value::<WorkspaceDiagnosticReportResult>(report) {
            Ok(report) => report,
            Err(error) => {
                self.emit(LspEvent::Log {
                    server: key.server.clone(),
                    message: format!("invalid workspace diagnostic report: {error}"),
                });
                self.finish_workspace_diagnostics(&key);
                return;
            }
        };
        let (items, complete) = match report {
            WorkspaceDiagnosticReportResult::Report(report) => (report.items, true),
            WorkspaceDiagnosticReportResult::Partial(report) => (report.items, false),
        };
        let known: Vec<PathBuf> = self
            .workspace_diagnostics
            .result_ids
            .keys()
            .filter(|(client, identifier, _)| client == &key && identifier == &pending.identifier)
            .map(|(_, _, path)| path.clone())
            .collect();
        let encoding = self
            .clients
            .get(&key)
            .map_or(PositionEncodingKind::UTF16, |client| {
                client.encoding.clone()
            });
        let mut seen = HashSet::new();
        for item in items {
            self.apply_workspace_report(&key, &pending.identifier, &encoding, item, &mut seen);
        }
        if complete {
            for path in known {
                if !seen.contains(&path) {
                    self.clear_workspace_path(&key, &pending.identifier, path);
                }
            }
        }
        self.finish_workspace_diagnostics(&key);
    }

    fn apply_workspace_report(
        &mut self,
        key: &ClientKey,
        identifier: &Option<String>,
        encoding: &PositionEncodingKind,
        report: WorkspaceDocumentDiagnosticReport,
        seen: &mut HashSet<PathBuf>,
    ) {
        match report {
            WorkspaceDocumentDiagnosticReport::Full(report) => {
                let Some(path) = path_from_uri(&report.uri) else {
                    return;
                };
                let path = workspace::absolute(&path);
                seen.insert(path.clone());
                if !self.workspace_version_matches(&path, report.version) {
                    return;
                }
                let Some(text) = self.text_for_path(&path) else {
                    self.emit(LspEvent::Log {
                        server: key.server.clone(),
                        message: format!(
                            "cannot read {} for workspace diagnostics",
                            path.display()
                        ),
                    });
                    return;
                };
                let diagnostics = convert_diagnostics(
                    &report.full_document_diagnostic_report.items,
                    &text,
                    encoding,
                );
                self.record_workspace_result_id(
                    key,
                    identifier,
                    &path,
                    report.full_document_diagnostic_report.result_id,
                );
                self.emit(LspEvent::Diagnostics(DiagnosticsEvent {
                    server: key.server.clone(),
                    origin: DiagnosticOrigin::Pull,
                    identifier: identifier.clone(),
                    path,
                    version: None,
                    diagnostics,
                }));
            }
            WorkspaceDocumentDiagnosticReport::Unchanged(report) => {
                let Some(path) = path_from_uri(&report.uri) else {
                    return;
                };
                let path = workspace::absolute(&path);
                seen.insert(path.clone());
                self.record_workspace_result_id(
                    key,
                    identifier,
                    &path,
                    Some(report.unchanged_document_diagnostic_report.result_id),
                );
            }
        }
    }

    fn workspace_version_matches(&self, path: &Path, version: Option<i64>) -> bool {
        let Some(version) = version else {
            return true;
        };
        self.documents
            .get(path)
            .is_none_or(|document| i64::from(document.version) == version)
    }

    fn text_for_path(&self, path: &Path) -> Option<Rope> {
        if let Some(document) = self.documents.get(path) {
            return Some(document.text.clone());
        }
        std::fs::read_to_string(path)
            .ok()
            .map(|text| Rope::from_str(&text))
    }

    fn record_workspace_result_id(
        &mut self,
        key: &ClientKey,
        identifier: &Option<String>,
        path: &Path,
        result_id: Option<String>,
    ) {
        let cache_key = (key.clone(), identifier.clone(), path.to_path_buf());
        match result_id {
            Some(result_id) => {
                self.workspace_diagnostics
                    .result_ids
                    .insert(cache_key, result_id);
            }
            None => {
                self.workspace_diagnostics.result_ids.remove(&cache_key);
            }
        }
    }

    fn clear_workspace_path(
        &mut self,
        key: &ClientKey,
        identifier: &Option<String>,
        path: PathBuf,
    ) {
        self.workspace_diagnostics.result_ids.remove(&(
            key.clone(),
            identifier.clone(),
            path.clone(),
        ));
        self.emit(LspEvent::Diagnostics(DiagnosticsEvent {
            server: key.server.clone(),
            origin: DiagnosticOrigin::Pull,
            identifier: identifier.clone(),
            path,
            version: None,
            diagnostics: Vec::new(),
        }));
    }

    fn finish_workspace_diagnostics(&mut self, key: &ClientKey) {
        self.emit(LspEvent::WorkspaceDiagnostics(WorkspaceDiagnosticEvent {
            server: key.server.clone(),
            state: WorkspaceDiagnosticState::Finished,
        }));
    }
}
