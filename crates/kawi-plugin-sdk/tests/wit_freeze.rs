use sha2::{Digest, Sha256};

const WIT: &[u8] = include_bytes!("../wit/plugin.wit");
const FROZEN_SHA256: &str = "9e1f752a8cbe2c0e90910e69610aec9153609775d53e08356e85dcf7ff228784";

#[test]
fn plugin_wit_is_frozen() {
    let digest = Sha256::digest(WIT);
    assert_eq!(format!("{digest:x}"), FROZEN_SHA256);
}
