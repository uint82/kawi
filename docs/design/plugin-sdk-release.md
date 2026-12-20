# Plugin SDK release

Status: automated by the `release-sdk` workflow.

## Setup

Set the `CARGO_REGISTRY_TOKEN` repository secret to a crates.io API token with publish access to `kawi-plugin-sdk`.

## Versioning

`kawi-plugin-sdk` is versioned independently from the editor. The SDK version and the WIT package version must match. The plugin contract is Experimental and versioned; the current package is `kawi:plugin@0.14.0`. Do not edit `plugin.wit` or bump the package version for an ordinary SDK release. A deliberate contract revision updates `plugin.wit`, metadata, snapshots, generated code, the SDK version, fixtures, and documentation together as one reviewed change. Components built against an earlier package must be rebuilt.

## Checklist

1. For a contract revision, update `crates/kawi-plugin-sdk/wit/plugin.wit`, `plugin.metadata.toml`, the frozen snapshot hashes in `crates/kawi-plugin-sdk/tests/wit_freeze.rs`, and the generated outputs together. For an SDK-only release, leave the WIT, metadata, and freeze snapshot unchanged and confirm the freeze test passes.
2. Update `crates/kawi-plugin-sdk/Cargo.toml`, the root `Cargo.toml`, `examples/wasm-trim/Cargo.toml`, `crates/kawi/src/plugin_cli/scaffold.rs`, and documentation that pins the current version. Update the package namespace in fixtures when the contract revision changes it.
3. Rebuild the WASM fixtures and trim example, refresh `Cargo.lock`, and confirm the freeze test and contract checks pass.
4. Run `cargo publish --dry-run -p kawi-plugin-sdk --locked`.
5. Run `git diff --exit-code -- crates/kawi-plugin/tests/fixtures/wasm examples/wasm-trim` after a rebuild.
6. Merge the release change.
7. Tag `kawi-plugin-sdk-v<version>` on `main` and push the tag. The workflow publishes the crate and builds the scaffold from crates.io.
8. Confirm the workflow published the version and the published scaffold test passed.

## Rollback

Yank the release with `cargo yank --version <version> kawi-plugin-sdk` and publish a patch version. Do not reuse the yanked version.
