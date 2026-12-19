use kawi_plugin::{
    validate_panel_open, validate_panel_update, PanelOpenParams, PanelOpenResult, PanelParams,
    PanelUpdateParams, RpcError,
};
use serde_json::Value;

use super::super::host_methods::{invalid_params, json_result};
use crate::app::App;

impl App {
    pub(crate) fn plugin_panel_open(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let mut params: PanelOpenParams = serde_json::from_value(params).map_err(invalid_params)?;
        validate_panel_open(&params)?;
        let focus = params.focus;
        params.focus = false;
        let panel = self.plugin_ui.allocate_panel(plugin)?;
        self.plugin_panel.open_with_id(plugin, params, panel);
        self.sync_plugin_panel_size();
        if focus {
            self.focus_plugin_panel_id(panel);
        }
        let rect = self.plugin_panel_rect_for(panel);
        json_result(PanelOpenResult {
            panel,
            width: dimension(rect.map(|rect| rect.width)),
            height: dimension(rect.map(|rect| rect.height)),
        })
    }

    pub(crate) fn plugin_panel_update(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: PanelUpdateParams = serde_json::from_value(params).map_err(invalid_params)?;
        validate_panel_update(&params)?;
        self.plugin_ui.validate_panel(plugin, params.panel)?;
        self.plugin_panel.update(plugin, params)?;
        self.sync_plugin_panel_size();
        Ok(Value::Null)
    }

    pub(crate) fn plugin_panel_focus(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: PanelParams = serde_json::from_value(params).map_err(invalid_params)?;
        self.plugin_ui.validate_panel(plugin, params.panel)?;
        let id = params.panel;
        if self.plugin_panel_rect_for(id).is_none() {
            return Ok(Value::Null);
        }
        self.focus_plugin_panel_id(id);
        Ok(Value::Null)
    }

    pub(crate) fn plugin_panel_close(
        &mut self,
        plugin: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let params: PanelParams = serde_json::from_value(params).map_err(invalid_params)?;
        self.plugin_ui.validate_panel(plugin, params.panel)?;
        let id = params.panel;
        self.plugin_panel.close(plugin, params)?;
        self.plugin_ui.release_handle(id);
        self.sync_plugin_panel_size();
        Ok(Value::Null)
    }
}

fn dimension(value: Option<usize>) -> u32 {
    value
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or_default()
}
