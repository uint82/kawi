use super::finish_wasm_result;
use crate::error::PluginError;

#[test]
fn expired_call_rejects_a_successful_result() {
    assert_eq!(
        finish_wasm_result::<()>(Some(PluginError::Timeout), Ok(())),
        Err(PluginError::Timeout)
    );
}

#[test]
fn canceled_call_rejects_a_successful_result() {
    assert_eq!(
        finish_wasm_result::<()>(Some(PluginError::Restart), Ok(())),
        Err(PluginError::Restart)
    );
}
