use sha2::{Digest, Sha256};

const WIT: &[u8] = include_bytes!("../wit/plugin.wit");
const FROZEN_SHA256: &str = "68f106dda66a909e8e6a8c6784c7179c71f99585279cee945928835cb38f916b";

#[test]
fn plugin_wit_is_frozen() {
    let digest = Sha256::digest(WIT);
    assert_eq!(format!("{digest:x}"), FROZEN_SHA256);
}
