#!/bin/sh
set -eu

dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
target="$dir/target/wasm32-wasip2/release/panels_fixture.wasm"

cd "$dir"
. "$dir/../rustflags.sh"
set_reproducible_rustflags

cargo build --manifest-path "$dir/Cargo.toml" --release --target wasm32-wasip2
cp "$target" "$dir/../panel-plugin.wasm"
