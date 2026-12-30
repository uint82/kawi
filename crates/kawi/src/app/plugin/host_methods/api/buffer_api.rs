use std::path::Path;

use kawi_editor::{BufferError, BufferInfo as EditorBufferInfo};
use kawi_plugin::{
    ApplyEditParams, BufferCloseParams, BufferCreateParams, BufferGetLinesParams, BufferGetParams,
    BufferInfo, BufferOpenParams, BufferState, Capability, RpcError, INTERNAL_ERROR,
};
use serde_json::Value;

use super::super::super::super::App;
use super::super::lines::line_range;
use super::super::{ensure_response_text_fits, invalid_params, json_result};
use super::ensure_active_buffer;

impl App {
    pub(super) fn plugin_buffer_list(&self) -> Result<Value, RpcError> {
        let infos = self
            .editor
            .buffer_infos()
            .into_iter()
            .map(|info| BufferInfo {
                buffer: info.number as u64,
                revision: info.revision,
                modified: self.editor.buffer_is_dirty(info.number).unwrap_or(false),
                resolved_path: self.resolved_path(info.path.as_deref()),
                path: info.path,
                language: info.language,
            })
            .collect::<Vec<_>>();
        json_result(infos)
    }

    pub(super) fn plugin_buffer_get(&self, params: Value) -> Result<Value, RpcError> {
        let params: BufferGetParams = serde_json::from_value(params).map_err(invalid_params)?;
        let state = self
            .buffer_state(params.buffer, params.include_text)?
            .ok_or_else(|| RpcError::buffer_not_found(params.buffer))?;
        json_result(state)
    }

    pub(super) fn plugin_buffer_get_lines(&self, params: Value) -> Result<Value, RpcError> {
        let params: BufferGetLinesParams =
            serde_json::from_value(params).map_err(invalid_params)?;
        let info = self
            .buffer_info(params.buffer)
            .ok_or_else(|| RpcError::buffer_not_found(params.buffer))?;
        let snapshot = self
            .editor
            .buffer_snapshot(info.number)
            .ok_or_else(|| RpcError::buffer_not_found(params.buffer))?;
        let range = line_range(
            &snapshot,
            params.buffer,
            info.revision,
            params.start_line,
            params.line_count,
        )?;
        json_result(range)
    }

    pub(super) fn plugin_buffer_open(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: BufferOpenParams = serde_json::from_value(params).map_err(invalid_params)?;
        let Some(path) = self.plugins.resolve_buffer_path(plugin, &params.path) else {
            return Err(self
                .plugins
                .capability_error(plugin, Capability::EditorBuffersWrite));
        };
        self.open_file_location(Path::new(&path), None, None)
            .map_err(|diagnostic| RpcError::invalid_params(diagnostic.render()))?;
        self.sync_active_window();
        let buffer = self.editor.buffer_number() as u64;
        let state = self
            .buffer_state(buffer, false)?
            .ok_or_else(|| RpcError::buffer_not_found(buffer))?;
        json_result(state)
    }

    pub(super) fn plugin_buffer_create(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: BufferCreateParams = serde_json::from_value(params).map_err(invalid_params)?;
        let number = self.editor.create_scratch_buffer(&params.text, false);
        let buffer = number as u64;
        self.plugins.claim_buffer(plugin, buffer);
        let state = self
            .buffer_state(buffer, false)?
            .ok_or_else(|| RpcError::buffer_not_found(buffer))?;
        json_result(state)
    }

    pub(super) fn plugin_buffer_close(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: BufferCloseParams = serde_json::from_value(params).map_err(invalid_params)?;
        let number = usize::try_from(params.buffer).map_err(|_| {
            RpcError::invalid_params(format!("buffer id out of range: {}", params.buffer))
        })?;
        if !self.plugins.owns_buffer(plugin, params.buffer) {
            return Err(RpcError::buffer_not_owned(params.buffer));
        }
        if self.editor.buffer_is_dirty(number).is_none() {
            self.plugins.release_buffer(plugin, params.buffer);
            return Err(RpcError::buffer_not_found(params.buffer));
        }
        if let Err(error) = self.editor.close_buffer(number, params.force) {
            if !matches!(&error, BufferError::NoWrite(_)) {
                self.plugins.release_buffer(plugin, params.buffer);
            }
            return Err(match error {
                BufferError::NoWrite(_) => RpcError::buffer_modified(params.buffer),
                _ => RpcError::buffer_not_found(params.buffer),
            });
        }
        self.plugins.release_buffer(plugin, params.buffer);
        self.reconcile_unlisted_buffers();
        json_result(())
    }

    pub(super) fn plugin_buffer_apply_edit(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: ApplyEditParams = serde_json::from_value(params).map_err(invalid_params)?;
        let number = ensure_active_buffer(self, params.buffer)?;
        let path = self.editor.buffer_path(number);
        if !self.plugins.allows_buffer_edit(plugin, params.buffer, path) {
            return Err(self
                .plugins
                .capability_error(plugin, Capability::EditorBuffersWrite));
        }
        let params = serde_json::to_value(params)
            .map_err(|error| RpcError::new(INTERNAL_ERROR, error.to_string()))?;
        self.plugin_apply_edit(params)
    }

    fn buffer_info(&self, buffer: u64) -> Option<EditorBufferInfo> {
        let number = usize::try_from(buffer).ok()?;
        self.editor
            .buffer_infos()
            .into_iter()
            .find(|info| info.number == number)
    }

    fn buffer_state(
        &self,
        buffer: u64,
        include_text: bool,
    ) -> Result<Option<BufferState>, RpcError> {
        let Some(info) = self.buffer_info(buffer) else {
            return Ok(None);
        };
        let Some(modified) = self.editor.buffer_is_dirty(info.number) else {
            return Ok(None);
        };
        let text = if include_text {
            let Some(snapshot) = self.editor.buffer_snapshot(info.number) else {
                return Ok(None);
            };
            ensure_response_text_fits(snapshot.len_bytes())?;
            Some(snapshot.to_string())
        } else {
            None
        };
        let resolved_path = self.resolved_path(info.path.as_deref());
        Ok(Some(BufferState {
            buffer,
            revision: info.revision,
            modified,
            text,
            resolved_path,
            path: info.path,
            language: info.language,
        }))
    }
}
