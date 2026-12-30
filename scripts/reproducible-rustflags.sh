set_reproducible_rustflags() {
    root=$1
    fixed_metadata=${2:-}
    rustc_hash=$(rustc -vV | sed -n 's/^commit-hash: //p')
    if [ -n "$rustc_hash" ]; then
        sysroot=$(rustc --print sysroot)
        cargo_home=${CARGO_HOME:-"$HOME/.cargo"}
        cargo_home=${cargo_home%/}
        RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$sysroot/lib/rustlib/src/rust=/rustc/$rustc_hash"
        RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$cargo_home=/cargo"
        RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$root=/kawi"
        export RUSTFLAGS
        if [ -n "$fixed_metadata" ]; then
            KAWI_FIXED_CRATE_METADATA=$fixed_metadata
            RUSTC_WRAPPER="$root/scripts/reproducible-rustc.sh"
            export KAWI_FIXED_CRATE_METADATA RUSTC_WRAPPER
        fi
    fi
}
