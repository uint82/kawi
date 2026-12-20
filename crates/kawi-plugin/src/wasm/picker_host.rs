use wasmtime::component::{Accessor, HasSelf};

use super::async_streams::interactive_request;
use super::bindings::kawi::plugin::types::Error;
use super::bindings::kawi::plugin::ui_picker::{
    self, PickerItem, PickerOutcome, PickerParams as WitPickerParams,
};
use super::convert::error_from_rpc;
use super::state::{decode_json, serialize_params, WasmState};
use crate::protocol::{
    PickerItem as ProtocolPickerItem, PickerOutcome as ProtocolPickerOutcome,
    PickerParams as ProtocolPickerParams,
};

impl ui_picker::Host for WasmState {}

impl ui_picker::HostWithStore<WasmState> for HasSelf<WasmState> {
    async fn pick(
        accessor: &Accessor<WasmState, Self>,
        params: WitPickerParams,
    ) -> Result<PickerOutcome, Error> {
        let params = ProtocolPickerParams {
            title: params.title,
            items: params.items.into_iter().map(item_to_protocol).collect(),
            selected: params.selected,
        };
        let encoded = serialize_params(params)?;
        let future = accessor.with(|mut access| {
            interactive_request(access.data_mut().bridge.clone(), "ui.picker", encoded)
        });
        let value = future.await.map_err(error_from_rpc)?;
        let outcome: ProtocolPickerOutcome = decode_json(value)?;
        Ok(outcome_to_wit(outcome))
    }
}

fn item_to_protocol(item: PickerItem) -> ProtocolPickerItem {
    ProtocolPickerItem {
        id: item.id,
        label: item.label,
        detail: item.detail,
        deprecated: item.deprecated,
    }
}

fn outcome_to_wit(outcome: ProtocolPickerOutcome) -> PickerOutcome {
    match outcome {
        ProtocolPickerOutcome::Selected(id) => PickerOutcome::Selected(id),
        ProtocolPickerOutcome::Canceled => PickerOutcome::Canceled,
    }
}
