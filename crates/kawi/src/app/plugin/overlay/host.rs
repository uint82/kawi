use kawi_plugin::{
    validate_overlay_open, validate_overlay_update, OverlayOpenParams, OverlayOpenResult,
    OverlayParams, OverlayUpdateParams, RpcError,
};
use serde_json::Value;

use super::super::host_methods::{invalid_params, json_result};
use crate::app::App;

impl App {
    pub(crate) fn plugin_overlay_open(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: OverlayOpenParams = serde_json::from_value(params).map_err(invalid_params)?;
        validate_overlay_open(&params)?;
        let focus = params.focus;
        let overlay = self.plugin_ui.allocate_overlay(plugin, focus)?;
        if focus {
            if let Err(error) = self.plugin_ui.add_overlay_focus(plugin, overlay) {
                self.plugin_ui.release_handle(overlay);
                return Err(error);
            }
        }
        self.plugin_overlays.open_with_id(plugin, params, overlay);
        let rect = self.plugin_overlay_rect_for(plugin, overlay);
        json_result(OverlayOpenResult {
            overlay,
            width: u32::try_from(rect.width).unwrap_or_default(),
            height: u32::try_from(rect.height).unwrap_or_default(),
        })
    }

    pub(crate) fn plugin_overlay_update(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: OverlayUpdateParams = serde_json::from_value(params).map_err(invalid_params)?;
        validate_overlay_update(&params)?;
        self.plugin_ui.validate_overlay(plugin, params.overlay)?;
        self.plugin_overlays
            .validate_active(plugin, params.overlay)?;
        // Check active state before queueing focus so a rejected update does not swallow editor keys.
        if params.focus == Some(true) {
            self.plugin_ui.add_overlay_focus(plugin, params.overlay)?;
        }
        let id = params.overlay;
        self.plugin_overlays.update(plugin, params)?;
        if self
            .plugin_overlays
            .view_for(plugin, id)
            .is_some_and(|view| !view.focus)
        {
            self.plugin_ui.remove_overlay_focus(id);
        }
        Ok(Value::Null)
    }

    pub(crate) fn plugin_overlay_close(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: OverlayParams = serde_json::from_value(params).map_err(invalid_params)?;
        self.plugin_ui.validate_overlay(plugin, params.overlay)?;
        let effect = self.plugin_overlays.close(plugin, params.overlay)?;
        self.plugin_ui.remove_overlay_focus(params.overlay);
        self.finish_overlay_effect(effect);
        Ok(Value::Null)
    }
}
