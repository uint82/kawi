use sha2::{Digest, Sha256};

const WIT: &[u8] = include_bytes!("../wit/plugin.wit");
const FROZEN_SHA256: &str = "71522d4b42d9efe4dafee4be95a7709221784b328a334a2b3f29db306d0cfacd";

#[test]
fn plugin_wit_is_frozen() {
    let digest = Sha256::digest(WIT);
    assert_eq!(format!("{digest:x}"), FROZEN_SHA256);
}
