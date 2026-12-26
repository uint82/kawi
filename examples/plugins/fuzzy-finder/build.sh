#!/bin/sh
set -eu

dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$dir/../../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-"$root/target"}

cd "$dir"
cargo build --quiet --manifest-path "$root/Cargo.toml" -p kawi
. "$root/scripts/reproducible-rustflags.sh"
set_reproducible_rustflags "$root"

"$target_dir/debug/kawi" plugin build "$dir"
