# Plugin SDK release

Status: automated by the `release-sdk` workflow.

## Setup

Set the `CARGO_REGISTRY_TOKEN` repository secret to a crates.io API token with publish access to `kawi-plugin-sdk`.

## Versioning

`kawi-plugin-sdk` is versioned independently from the editor and the WIT package. The WIT package version identifies the plugin contract; the current package is `kawi:plugin@0.15.0`. The SDK crate version identifies the Rust package release. Each SDK release targets one WIT package version.

The SDK follows Cargo SemVer. Before 1.0, Cargo treats a minor version as the breaking boundary. During Experimental, every contract revision bumps the WIT minor version, for example from `kawi:plugin@0.14.0` to `kawi:plugin@0.15.0`. A contract revision also bumps the SDK minor version because the target contract changed. The SDK version comes from its own release history rather than from the WIT version: in the current example both move from `0.14.0` to `0.15.0`, but the numbers are not derived from each other and an SDK-only release can move the SDK while the contract stays fixed.

An SDK-only release keeps the contract files unchanged. Existing plugin components load without a rebuild, and lockfiles change only to record the new SDK package version. A contract revision changes the WIT package and requires rebuilding components. Ship a supporting Kawi host release before publishing an SDK that targets a new contract.

## Version pin updates

Apply these updates for any SDK version bump:

1. Update the version in `crates/kawi-plugin-sdk/Cargo.toml` and the SDK dependency in `examples/wasm-trim/Cargo.toml`.
2. Refresh the root `Cargo.lock` and the standalone fixture lockfiles matching `crates/kawi-plugin/tests/fixtures/wasm/*/Cargo.lock` so their `kawi-plugin-sdk` versions match. Only those SDK version entries should change.
3. Update the version references in `docs/help/plugin-authoring.md` and `crates/kawi-plugin-sdk/README.md`, and update the SDK pin and test expectations in `crates/kawi/src/plugin_cli/scaffold.rs`.

The root `Cargo.toml` does not pin the SDK version and is not part of a release change. Fixture lockfiles change when the SDK version changes even though fixture sources and components do not. Do not rewrite accepted design records or historical design notes such as `docs/design/plugin-wasm.md`; update only docs that tell authors or maintainers which version to use.

## SDK-only release

Use this checklist when the contract stays unchanged. Do not rebuild plugin components.

1. Bump `crates/kawi-plugin-sdk/Cargo.toml` using the SDK SemVer rules and complete the version pin updates above.
2. Leave `crates/kawi-plugin-sdk/wit/plugin.wit`, `plugin.metadata.toml`, the snapshots in `wit_freeze.rs` and `plugin_contract.rs`, host-generated outputs, and fixture sources and components unchanged. Confirm the freeze and contract checks pass.
3. Run `cargo fmt --check`, `cargo clippy -q --workspace --all-targets -- -D warnings`, `cargo test -q --workspace`, and `cargo publish --dry-run -p kawi-plugin-sdk --locked`.
4. Merge the release commit to `main`, then follow [Tag and publish](#tag-and-publish).

## Contract revision

Use this checklist when `plugin.wit` or `plugin.metadata.toml` changes. Components must be rebuilt.

1. Bump the WIT package to the next Experimental minor version in `crates/kawi-plugin-sdk/wit/plugin.wit`, for example `kawi:plugin@0.14.0` to `kawi:plugin@0.15.0`. Bump the SDK minor version because the target contract changed, then complete the version pin updates above.
2. Update `plugin.metadata.toml`, the WIT source hash in `crates/kawi-plugin-sdk/tests/wit_freeze.rs`, the WIT and metadata hashes in `crates/kawi-plugin/tests/plugin_contract.rs`, and the SDK's target contract version together. Regenerate host outputs, update fixture sources, and rebuild the generated WASM fixtures and trim example. Leave the pinned old-contract fixture in `crates/kawi-plugin/tests/fixtures/wasm` unchanged so the version-mismatch test keeps a component built for an older contract.
3. Verify the rebuilt files are current with `git diff --exit-code -- crates/kawi-plugin/tests/fixtures/wasm examples/wasm-trim`, and confirm the freeze and contract checks pass.
4. Run `cargo fmt --check`, `cargo clippy -q --workspace --all-targets -- -D warnings`, `cargo test -q --workspace`, and `cargo publish --dry-run -p kawi-plugin-sdk --locked`.
5. Ship a Kawi host release that supports the new contract before publishing the SDK.
6. Merge the release commit to `main`, then follow [Tag and publish](#tag-and-publish).

## Tag and publish

1. Tag `kawi-plugin-sdk-v<version>` on the release commit and push the tag. The tagged commit must already pin the new SDK version everywhere because the workflow checks the tag against `Cargo.toml` and runs the published scaffold test after publishing.
2. Confirm the workflow published the version and the published scaffold test passed.

## Rollback

Yank the release with `cargo yank --version <version> kawi-plugin-sdk` and publish a patch version. Do not reuse the yanked version.
