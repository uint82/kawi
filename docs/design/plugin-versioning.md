# Plugin contract and SDK versioning

Status: Proposed, 2026-12-21. First slice of R1 in
`docs/design/rust-sdk-roadmap.md`.

## Problem

The WIT package and the Rust SDK are separate artifacts with separate
compatibility rules. The repo currently ties their version numbers together:

- `docs/design/plugin-sdk-release.md` requires the SDK crate version and WIT
  package version to match.
- `crates/kawi-plugin-sdk/src/lib.rs` asserts that the WIT package version
  equals `CARGO_PKG_VERSION`.

That makes an SDK helper fix or documentation release look like a plugin
contract revision. If the WIT version changes, every compiled plugin imports
the old package version and must be rebuilt. The component model does not
require that, and plugin authors should not rebuild only because the Rust
crate released.

## Decision

The WIT package version identifies the plugin contract. The SDK crate version
identifies the Rust package. They release independently, and each SDK release
targets one WIT package version.

| Artifact | Version | Identifies | Changes when |
| --- | --- | --- | --- |
| WIT contract | `kawi:plugin@<x.y.z>` | Host and guest ABI | A deliberate contract revision changes the WIT files |
| SDK crate | `kawi-plugin-sdk <x.y.z>` | The Rust package release | SDK code, helpers, docs, dependencies, or generated bindings change |
| Manifest `protocol` | Integer | The plugin manifest and RPC protocol | Its own protocol revision, unrelated to either version above |

## Rules

1. The WIT package version is the only contract version. The SDK exposes its
   target as `pub const WIT_VERSION: &str`; a test ties that value to
   `plugin.wit`. The SDK crate version never selects or implies a contract.
2. The SDK crate follows Cargo SemVer for its Rust API and host compatibility.
   Pre-1.0, a breaking SDK change or any change to the targeted WIT version
   bumps the SDK minor version. A compatible fix or addition bumps the patch
   version.
3. An SDK-only release keeps `crates/kawi-plugin-sdk/wit/plugin.wit`,
   `plugin.metadata.toml`, the WIT freeze snapshot, host-generated bindings and
   policy, and WASM fixtures unchanged. Existing plugin components keep
   loading without a rebuild.
4. A contract revision updates the WIT package, metadata, frozen snapshot,
   host-generated outputs, fixtures, authoring docs, and `WIT_VERSION`
   together. It bumps the SDK minor version because the target contract
   changed, even when the Rust API stays source-compatible. The supporting Kawi
   host release ships before the SDK release. The SDK version is chosen from
   its own release rules; it does not copy the WIT number.
5. During Experimental, every contract revision bumps the WIT minor version,
   for example `0.14.0` to `0.15.0`. A `0.x` minor is the breaking boundary, so
   old components are not accidentally linked to the new contract. Do not
   publish WIT patch revisions while Experimental.
6. The host accepts only the current Experimental contract. Do not rely on
   Wasmtime's semver-aware linker matching or newer canonical interface name
   behavior; the generated bindings and capability policy are keyed to the
   exact contract version. Revisit this rule in P4.5 once stable compatibility
   rules exist.
7. A component built for another contract fails before activation with a
   message naming the required contract, the host contract, and the rebuild
   step. The version fixtures in R1 cover this path.
8. Release tags keep using the SDK crate version, as in
   `kawi-plugin-sdk-v<version>`. The release checklist records the contract
   version separately.

## Current coupling points

- `crates/kawi-plugin-sdk/src/lib.rs:35` tests that the WIT package version
  matches the crate version. Replace it with `pub const WIT_VERSION` and a test
  tying that constant to the bundled WIT package.
- `crates/kawi-plugin-sdk/tests/wit_freeze.rs` pins the WIT source. Keep it.
  Update it only for a deliberate contract revision.
- `crates/kawi-plugin-sdk/wit/plugin.metadata.toml` and
  `crates/kawi-plugin/src/bin/plugin-contract/` describe the contract. They
  stay unchanged for an SDK-only release.
- `crates/kawi/src/plugin_cli/scaffold.rs:6` pins the latest published SDK
  version for new projects. It follows the SDK release, not the WIT version.
- `docs/design/plugin-sdk-release.md` currently requires the versions to
  match and mixes SDK-only and contract steps in one checklist. Split that
  checklist.
- `docs/help/plugin-authoring.md` and `crates/kawi-plugin-sdk/README.md` pin
  both numbers without explaining which one requires a rebuild.
- `.github/workflows/release-sdk.yml` checks the tag against the SDK crate
  version. It already has no dependency on the WIT version and needs no
  planned change.

## Implementation slices

Each slice is one branch from `main`, merged before the next slice. Keep each
slice to its listed files. Run the normal formatting, lint, and test commands
before opening the PR.

### R1.1 Publish the version policy and update release docs

Type: docs only.

Files:

- `docs/design/plugin-sdk-release.md`
- `docs/help/plugin-authoring.md`
- `crates/kawi-plugin-sdk/README.md`

Changes:

- Describe the WIT contract version and SDK crate version as separate
  versions.
- Split the release checklist into an SDK-only release and a contract
  revision. The SDK-only path changes crate metadata, `Cargo.lock`, and the
  scaffold pin, and leaves WIT, metadata, freeze snapshot, host outputs, and
  fixtures untouched.
- State that an SDK-only release does not require plugin rebuilds, while a
  contract revision does.
- Require a minor SDK bump whenever the targeted WIT version changes, and put
  the supporting Kawi host release before the SDK release.
- Document the release commit order: update `Cargo.toml`, refresh
  `Cargo.lock` with `cargo update --workspace`, and update the scaffold and
  docs pins before tagging. The `release-sdk` workflow runs the published
  scaffold test after publishing, so the tagged commit must already name the
  new SDK version.
- Explain that the next contract revision uses WIT `0.15.0` and a new SDK minor
  version, but neither number is derived from the other.

Done when a maintainer can follow either checklist without touching files that
belong to the other kind of release.

### R1.2 Remove the equality test and expose the WIT target

Type: test change with one public constant.

Files:

- `crates/kawi-plugin-sdk/src/lib.rs`

Changes:

- Remove `wit_package_version_matches_the_crate_version`.
- Add `pub const WIT_VERSION: &str = "0.14.0";` with a doc comment explaining
  that it names the bundled WIT contract, not the SDK crate version.
- Add one test that reads `wit/plugin.wit` and asserts its package declaration
  is `kawi:plugin@<WIT_VERSION>`.
- Leave `plugin_wit_is_frozen` as the WIT snapshot guard. The host contract
  validation and `wit_package_matches_the_import_table` already keep the WIT
  package, metadata, and host policy aligned.

Tests:

- The new target test passes on the current `0.14.0` contract.
- Existing SDK and contract tests pass.
- A later SDK-only version bump keeps the same `WIT_VERSION` and passes. That
  is checked in R1.4 rather than by a unit test that would require bumping the
  crate version in normal CI.

### R1.3 Guard contract version bumps against the last release

Type: CI check.

Files:

- `scripts/check-contract-version.sh`
- `.github/workflows/ci.yml`

Changes:

- Find the newest released `kawi-plugin-sdk-v*` tag reachable from the branch
  and read `crates/kawi-plugin-sdk/wit/plugin.wit` and the SDK crate version at
  that tag. Fetch tags in CI; fail with a clear message if the baseline is
  missing or unreadable instead of silently passing.
- Compare that WIT with the current file. If it is unchanged, pass.
- If the WIT changed, require the current WIT package version to be the next
  Experimental minor version, and require a minor SDK bump from the released
  version. A contract revision cannot ship later as an SDK patch.
- Check these cases before merging: unchanged WIT passes; changed WIT with the
  same version fails; a patch-only WIT bump fails; a minor WIT bump with an
  unchanged SDK version fails; a minor WIT bump with a minor SDK bump passes.

Done when CI blocks a WIT content change without the required version bumps
and normal SDK-only changes pass.

### R1.4 Prove an SDK-only release

Type: release gate, not a separate source-code change.

Use the next SDK-only release branch as the proof:

1. Bump the SDK crate version in `crates/kawi-plugin-sdk/Cargo.toml`, refresh
   `Cargo.lock` with `cargo update --workspace`, and update the scaffold and
   docs pins from the R1.1 SDK-only checklist in the release commit before
   tagging. Accept the short window where `main` names an unpublished SDK
   version; the tag must already point at the version that `release-sdk` will
   publish. Leave WIT, contract metadata, freeze snapshot, host-generated
   files, and fixtures untouched.
2. Run `cargo fmt --check`, `cargo clippy -q --workspace --all-targets -- -D
   warnings`, and `cargo test -q --workspace`.
3. Run `cargo publish --dry-run -p kawi-plugin-sdk --locked`.
4. Confirm checked-in fixture components still target the current contract
   (presently `kawi:plugin@0.14.0`) and load without being rebuilt.
5. Publish with tag `kawi-plugin-sdk-v<version>` and confirm the workflow
   publishes the SDK and passes the published scaffold test.
6. Build a fresh scaffold from crates.io with the new SDK, without
   `--sdk-path`, and load and invoke it in the latest released Kawi. Record
   both versions in the findings log.

Done when the release publishes with unchanged contract files, existing
fixtures still load, and a plugin built from the new published SDK loads and
runs in released Kawi.

## R1 boundary

This plan covers SDK and WIT version separation only. Old and current contract
fixtures, the version mismatch load error, and the published compatibility
policy are the rest of R1 in `docs/design/rust-sdk-roadmap.md`. They can land
before or after these slices, but they must use the separated versions from
this plan.

## Out of scope

- Host support for loading multiple contract versions at once.
- Patch-compatible WIT revisions or semver-based contract matching.
- An SDK that targets more than one WIT contract version.
- Changing the manifest `protocol` field or the JSON protocol version.
- Non-Rust SDKs and cross-language conformance.
- Changes to `release-sdk.yml` unless the R1.4 rehearsal finds a real gap.

## References

- WIT package names, versions, and feature gates:
  https://github.com/WebAssembly/component-model/blob/main/design/mvp/WIT.md
- Wasmtime component linker name and semver matching:
  https://docs.wasmtime.dev/api/wasmtime/component/struct.Linker.html
- Cargo SemVer compatibility:
  https://doc.rust-lang.org/cargo/reference/semver.html
- Cargo lockfile refresh for workspace versions:
  https://doc.rust-lang.org/cargo/commands/cargo-update.html
- Cargo publish dry run and `--locked`:
  https://doc.rust-lang.org/cargo/commands/cargo-publish.html
