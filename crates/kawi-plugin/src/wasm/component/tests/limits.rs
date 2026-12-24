use std::fs;

use super::*;
use crate::component_reader::MAX_COMPONENT_BYTES;

#[test]
fn rejects_oversized_components_before_reading_them() {
    let path = std::env::temp_dir().join(format!(
        "kawi-oversized-component-{}.wasm",
        std::process::id()
    ));
    let file = fs::File::create(&path).unwrap();
    file.set_len(MAX_COMPONENT_BYTES + 1).unwrap();
    let runtime = WasmRuntime::new().unwrap();
    let error = runtime.inspect(&path, None, &[]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("component exceeds the maximum size"),
        "{error}"
    );
    fs::remove_file(path).unwrap();
}
