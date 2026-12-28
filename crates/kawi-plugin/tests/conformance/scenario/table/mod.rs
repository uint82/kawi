mod authoring;
mod core_parity;
mod faults;
mod fuzzy;
mod network;
mod payloads;
mod surround;
mod wasm;

use std::sync::LazyLock;

use super::Scenario;

static SCENARIOS: LazyLock<Vec<Scenario>> = LazyLock::new(|| {
    let mut rows = Vec::new();
    rows.extend_from_slice(core_parity::ROWS);
    rows.extend_from_slice(authoring::ROWS);
    rows.extend_from_slice(faults::ROWS);
    rows.extend_from_slice(wasm::ROWS);
    rows.extend_from_slice(payloads::ROWS);
    rows.extend_from_slice(network::ROWS);
    rows.extend_from_slice(fuzzy::ROWS);
    rows.extend_from_slice(surround::ROWS);
    rows
});

pub(crate) fn scenarios() -> &'static [Scenario] {
    &SCENARIOS
}
