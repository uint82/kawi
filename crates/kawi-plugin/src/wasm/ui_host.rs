use wasmtime::component::{Accessor, HasSelf};

use crate::protocol::{
    UiConfirmParams, UiInputParams, UiProgressFinishParams, UiProgressOpenResult,
    UiProgressStartParams, UiProgressUpdateParams, UiProgressUpdateResult, UiPromptOutcome,
    UiSelectParams,
};

use super::async_streams::interactive_request;
use super::bindings::kawi::plugin::types::{Error, PromptOutcome};
use super::bindings::kawi::plugin::{ui_progress, ui_prompt};
use super::convert::{error_from_rpc, prompt_outcome_to_wit};
use super::state::{decode_json, serialize_params, WasmState};

impl ui_prompt::Host for WasmState {}

impl ui_prompt::HostWithStore<WasmState> for HasSelf<WasmState> {
    async fn input(
        accessor: &Accessor<WasmState, HasSelf<WasmState>>,
        title: String,
        placeholder: Option<String>,
        value: Option<String>,
        max_length: Option<u32>,
    ) -> Result<PromptOutcome, Error> {
        let params = UiInputParams {
            title,
            placeholder,
            value,
            max_length,
        };
        prompt_request(accessor, "ui.input", serialize_params(params)?).await
    }

    async fn select(
        accessor: &Accessor<WasmState, HasSelf<WasmState>>,
        title: String,
        options: Vec<String>,
        selected: Option<u32>,
    ) -> Result<PromptOutcome, Error> {
        let params = UiSelectParams {
            title,
            options,
            selected,
        };
        prompt_request(accessor, "ui.select", serialize_params(params)?).await
    }

    async fn confirm(
        accessor: &Accessor<WasmState, HasSelf<WasmState>>,
        title: String,
        message: Option<String>,
    ) -> Result<PromptOutcome, Error> {
        let params = UiConfirmParams { title, message };
        prompt_request(accessor, "ui.confirm", serialize_params(params)?).await
    }
}

async fn prompt_request(
    accessor: &Accessor<WasmState, HasSelf<WasmState>>,
    method: &'static str,
    params: serde_json::Value,
) -> Result<PromptOutcome, Error> {
    let future = accessor
        .with(|mut access| interactive_request(access.data_mut().bridge.clone(), method, params));
    let value = future.await.map_err(error_from_rpc)?;
    prompt_outcome(value)
}

impl ui_progress::Host for WasmState {
    fn start(
        &mut self,
        title: String,
        message: Option<String>,
        fraction: Option<f32>,
    ) -> Result<u64, Error> {
        let params = serialize_params(UiProgressStartParams {
            title,
            message,
            fraction,
        })?;
        let value = self
            .bridge
            .request("ui.progress_start", params)
            .map_err(error_from_rpc)?;
        let result: UiProgressOpenResult = decode_json(value)?;
        Ok(result.id)
    }

    fn update(
        &mut self,
        id: u64,
        message: Option<String>,
        fraction: Option<f32>,
    ) -> Result<bool, Error> {
        let params = serialize_params(UiProgressUpdateParams {
            id,
            message,
            fraction,
        })?;
        let value = self
            .bridge
            .request("ui.progress_update", params)
            .map_err(error_from_rpc)?;
        let result: UiProgressUpdateResult = decode_json(value)?;
        Ok(result.canceled)
    }

    fn finish(&mut self, id: u64) -> Result<(), Error> {
        let params = serialize_params(UiProgressFinishParams { id })?;
        self.bridge
            .request("ui.progress_finish", params)
            .map(|_| ())
            .map_err(error_from_rpc)
    }
}

fn prompt_outcome(value: serde_json::Value) -> Result<PromptOutcome, Error> {
    let outcome: UiPromptOutcome = decode_json(value)?;
    Ok(prompt_outcome_to_wit(outcome))
}
