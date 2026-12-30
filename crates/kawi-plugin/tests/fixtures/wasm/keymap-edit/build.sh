#!/bin/sh
set -eu

dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$dir/../../../../../.." && pwd)
target="$dir/target/wasm32-wasip2/release/keymap_edit_fixture.wasm"

cd "$dir"
. "$root/scripts/reproducible-rustflags.sh"
set_reproducible_rustflags "$root" kawi-fixture

cargo build --manifest-path "$dir/Cargo.toml" --release --target wasm32-wasip2
cp "$target" "$dir/../keymap-edit.wasm"
