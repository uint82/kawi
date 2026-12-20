#!/bin/sh
set -eu

dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$dir/../../../../.." && pwd)
manifest="$dir/network/Cargo.toml"
target="$dir/network/target/wasm32-wasip2/release/network_fixture.wasm"

cd "$dir"
. "$root/scripts/reproducible-rustflags.sh"
set_reproducible_rustflags "$root"

cargo build --manifest-path "$manifest" --release --target wasm32-wasip2
cp "$target" "$dir/network.wasm"
