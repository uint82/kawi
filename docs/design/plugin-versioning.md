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
require the SDK crate and WIT package to share a version, and plugin authors
should not rebuild only because the Rust crate released.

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

1. The WIT package version is the only version of the component contract.
   The SDK exposes its target as `pub const WIT_VERSION: &str`; a test ties
   that value to `plugin.wit`. The SDK crate version never selects or implies
   a contract.
2. The SDK crate follows Cargo SemVer for its Rust API. Pre-1.0, treat the
   SDK minor version as the breaking boundary: a breaking SDK change or any
   change to the targeted WIT version bumps the minor version. Compatible
   fixes and additive API changes bump the patch version.
3. An SDK-only release keeps `crates/kawi-plugin-sdk/wit/plugin.wit`,
   `plugin.metadata.toml`, the WIT freeze snapshot, host-generated bindings and
   policy, and fixture sources and components unchanged. Lockfiles change only
   to record the new SDK package version. Existing plugin components keep
   loading without a rebuild.
4. A contract revision updates the WIT package, metadata, frozen snapshots,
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
   Wasmtime's semver-aware linker matching or Component Model interface
   version canonicalization; the generated bindings and capability policy are
   keyed to the exact contract version. Revisit this rule in P4.5 once stable
   compatibility rules exist.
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
- `crates/kawi-plugin-sdk/tests/wit_freeze.rs` pins the WIT source and repeats
  the `0.14.0` version check. Keep `plugin_wit_is_frozen`; remove the duplicate
  version check in R1.2.
- `crates/kawi-plugin-sdk/wit/plugin.metadata.toml` and
  `crates/kawi-plugin/src/bin/plugin-contract/` describe the contract. They
  stay unchanged for an SDK-only release.
- `crates/kawi-plugin/tests/plugin_contract.rs` snapshots WIT and metadata
  hashes. Update it only for a deliberate contract revision.
- `crates/kawi/src/plugin_cli/scaffold.rs:6` pins the latest published SDK
  version for new projects, and its tests assert the same string. It follows
  the SDK release, not the WIT version.
- `examples/wasm-trim/Cargo.toml` pins the SDK version in its path dependency,
  and the standalone WASM fixture `Cargo.lock` files record it. Update both on
  an SDK version bump; fixture sources and components do not change.
- `docs/design/plugin-sdk-release.md` currently requires the versions to
  match and mixes SDK-only and contract steps in one checklist. Split that
  checklist.
- `docs/help/plugin-authoring.md` and `crates/kawi-plugin-sdk/README.md` pin
  both numbers without explaining which one requires a rebuild.
- `.github/workflows/release-sdk.yml` checks the tag against the SDK crate
  version. It already has no dependency on the WIT version and needs no
  planned change.

## Implementation slices

Each slice is one branch from `main`, merged before the next slice. R1.4 uses
the next SDK-only release branch instead. Keep each slice to its listed files.
Run the normal formatting, lint, and test commands before opening the PR.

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
  revision. The SDK-only path updates the SDK and example version pins, root
  and fixture lockfiles, the scaffold pin and its test expectations, and the
  authoring and README pins. It leaves WIT, metadata, the freeze snapshots,
  host outputs, and fixture sources and components unchanged.
- In the contract revision checklist, cover both hash snapshots:
  `crates/kawi-plugin/tests/plugin_contract.rs` hashes WIT and metadata, while
  `crates/kawi-plugin-sdk/tests/wit_freeze.rs` freezes the WIT source. The
  current checklist names only `wit_freeze.rs`.
- Remove the root `Cargo.toml` pin step from the release checklist; the root
  workspace manifest does not list the SDK version. List the real pins:
  `examples/wasm-trim/Cargo.toml`, `crates/kawi/src/plugin_cli/scaffold.rs`,
  and the docs above. Note that fixture lockfiles change when the SDK version
  changes even though their sources and components do not.
- Keep accepted ADRs and historical design notes as written; update only docs
  that tell authors or maintainers which SDK or contract version to use.
- State that an SDK-only release does not require plugin rebuilds, while a
  contract revision does.
- Require a minor SDK bump whenever the targeted WIT version changes, and put
  the supporting Kawi host release before the SDK release.
- Document the release commit order: update the SDK and example manifests,
  refresh the root and fixture lockfiles, and update the scaffold and docs pins
  before tagging. The `release-sdk` workflow runs the published scaffold test
  after publishing, so the tagged commit must already name the new SDK
  version.
- Use `0.14.0` to `0.15.0` as the current example to explain that a contract
  revision uses the next WIT minor and a new SDK minor version, but neither
  number is derived from the other.

Done when a maintainer can follow either checklist without touching files that
belong to the other kind of release.

### R1.2 Remove the equality test and expose the WIT target

Type: test change with one public constant.

Files:

- `crates/kawi-plugin-sdk/src/lib.rs`
- `crates/kawi-plugin-sdk/tests/wit_freeze.rs`

Changes:

- Remove `wit_package_version_matches_the_crate_version`.
- Add `pub const WIT_VERSION: &str = "0.14.0";` with a doc comment explaining
  that it names the bundled WIT contract, not the SDK crate version.
- Add one test that reads `wit/plugin.wit` and asserts its package declaration
  is `kawi:plugin@<WIT_VERSION>`.
- Remove `plugin_wit_stays_on_0_14_0` from `wit_freeze.rs`. Keep
  `plugin_wit_is_frozen` as the WIT snapshot guard. The host contract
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

- Read the current `crates/kawi-plugin-sdk/wit/plugin.wit` package version and
  `crates/kawi-plugin-sdk/Cargo.toml` version.
- Find the newest released `kawi-plugin-sdk-v*` tag reachable from the branch,
  sorted by version. Read the WIT, metadata, and SDK crate version from that
  tag. Fail with a clear message when no tag is reachable or a baseline file is
  missing or unreadable, or a version cannot be parsed; never treat a missing
  baseline as a pass.
- Set `fetch-depth: 0` on `actions/checkout@v5` in the `check` job. Full history
  is required for reachable tags and ancestry; a shallow clone with fetched tags
  is not enough for `git tag --merged`.
- Compare current `plugin.wit` and `plugin.metadata.toml` with the released
  copies. If both are unchanged, pass.
- If either contract source changed since the release, require the current WIT
  package version to be exactly the next Experimental minor version
  (`0.<minor + 1>.0`). Require the current SDK version to have a higher minor
  version than the released SDK (or a higher major version). A contract
  revision cannot ship as a WIT patch or an SDK patch.
- Also compare both contract sources with the change base:
  `github.event.pull_request.base.sha` on pull requests and
  `github.event.before` on pushes to `main`. If either differs from that base,
  require the current WIT package version to differ from the base version too.
  This catches an unversioned contract edit after an earlier unreleased WIT bump,
  where comparing only with the last release would pass. The guard treats any
  byte change in either contract source as a contract edit.
- Check these cases before merging: unchanged contract sources pass; changed
  WIT or metadata with the same version fails; a patch-only or skipped WIT bump
  fails; a minor WIT bump with an unchanged or patch-only SDK version fails; a
  minor WIT bump with a minor SDK bump passes; a metadata-only capability edit
  without a WIT version bump fails; a missing tag, unreadable baseline file, or
  malformed package or crate version fails; a contract edit after an earlier
  unreleased minor bump fails when the version is not changed again.

Done when CI blocks an unversioned WIT or metadata edit against both the change
base and last release, blocks the wrong WIT or SDK bump, fails on a missing or
malformed baseline, and normal SDK-only changes pass.

### R1.4 Prove an SDK-only release

Type: release gate, not a separate source-code change.

Use the next SDK-only release branch as the proof:

1. Follow the R1.1 SDK-only checklist in the release commit before tagging:
   bump `crates/kawi-plugin-sdk/Cargo.toml`, update
   `examples/wasm-trim/Cargo.toml`, refresh the root and fixture lockfiles, and
   update the scaffold and docs pins. Accept the short window where `main`
   names an unpublished SDK version; the tag must already point at the version
   that `release-sdk` will publish. Leave WIT, contract metadata, freeze
   snapshots, host-generated files, and fixture sources and components
   unchanged.
2. Run `cargo fmt --check`, `cargo clippy -q --workspace --all-targets -- -D
   warnings`, and `cargo test -q --workspace`.
3. Run `cargo publish --dry-run -p kawi-plugin-sdk --locked`.
4. Confirm `WIT_VERSION` and checked-in fixture components still target the
   current contract (presently `kawi:plugin@0.14.0`) and components load
   without being rebuilt.
5. Publish with tag `kawi-plugin-sdk-v<version>` and confirm the workflow
   publishes the SDK and passes the published scaffold test.
6. Build a fresh scaffold from crates.io with the new SDK, without
   `--sdk-path`, and load and invoke it in the latest released Kawi that
   supports the current contract. Record both versions in the findings log.
   No Kawi release currently targets `kawi:plugin@0.14.0`; the latest tag
   `v0.1.0-alpha.1` targets `0.7.0`, so R1.4 stays open until a supporting Kawi
   release exists. Do not substitute a local or `main` build for the released
   host.

Done when a Kawi release that supports the current contract exists, the SDK
release publishes with unchanged contract files and fixture sources and
components, existing fixtures still load, and a plugin built from the new
published SDK loads and runs in that released Kawi.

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
- GitHub checkout full history for tags and refs:
  https://github.com/actions/checkout#fetch-all-history-for-all-tags-and-branches
