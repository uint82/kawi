# Plugin system v2 direction

Status: Accepted, 2026-12-19. This ADR supersedes the rollout stance in
`docs/design/plugin-wasm.md` (plugins remain a frozen escape hatch until 1.0).
The runtime safety design in that document stays in force until a later ADR
supersedes specific parts of it. Implementation follows in separate PRs; this
ADR records the direction and roadmap. The roadmap was revised on 2026-12-19
after auditing the plan against the implementation; Phase 1 and the coordinated
Phase 2 contract revision (`kawi:plugin@0.14.0`) are implemented as of
2026-12-20.

## Context and Problem Statement

At the time of this decision, `kawi:plugin@0.13.0` was frozen and the WASM
runtime was opt-in (`--features wasm`). The process runtime was removed, so
WASM components were the only plugin runtime, and CI asserted that the default
build contained no Wasmtime.

The editor core is version `0.1.0-alpha.1` and still pre-1.0, but the
maintainer has used it as the daily editor for a week, including solving
LeetCode-style problems, without the core editing workflow getting in the way.
That supports dogfooding the editor. It says nothing about plugin API
stability: the contract is still large, defined in several places that must
agree (WIT worlds, JSON-RPC protocol types, the WASM import policy table, and
the capability and maturity registries), and Rust is the only SDK.

Question: should the plugin runtime ship by default while the plugin API is
still experimental, and what has to happen before the API can be called
stable?

## Decision Drivers

- Plugin authors need real users to find bugs; an opt-in runtime has almost none.
- Shipping the runtime must not be read as a stability promise for the API.
- The API has to be defined once before it can be frozen responsibly.
- Default-on has a measurable cost (binary size, startup, dependency tree)
  that needs a before snapshot.
- WASM-only keeps one sandbox model to audit. A trusted in-process scripting
  tier would be a second model.

## Considered Options

### Keep the runtime opt-in and frozen

No change. The contract would have stayed at 0.13.0 and the attack and
maintenance surface of the default binary would have stayed small.

- Good, because nothing about the shipped binary changes.
- Bad, because plugin work gets almost no dogfooding, so stability problems
  stay hidden until release pressure arrives.

### Ship the runtime by default now, API stays Experimental (chosen)

Release archives and Cargo installs include the WASM runtime. The plugin API
keeps its Experimental label: breaking changes are allowed between releases,
with changelog notes, until the stabilization criteria below are met.

- Good, because plugins get real usage early, while the label gives authors
  no false promise.
- Bad, because every user pays the binary size cost, and early plugins may
  break as the API hardens.

### Wait until the plugin API is stable, then ship by default

Do the hardening first, flip the default last.

- Good, because default-on lands together with a stable API.
- Bad, because hardening without users is guesswork, and the flip is delayed
  by the longest part of the work.

## Decision Outcome

Chosen: ship the runtime by default now, API stays Experimental.

- Both release archives and Cargo installs enable the WASM runtime by
  default. An opt-out build (`--no-default-features`) stays available.
- The plugin host API is Experimental and breakable until a superseding ADR
  declares it stable. No plugin 1.0 contract is promised by this ADR.
- The contract remains versioned and Experimental. It changes only through a
  deliberate coordinated revision with a new package version; the current
  revision is `kawi:plugin@0.14.0`. Default-on changed packaging, not API
  stability.
- WASM remains the only plugin runtime. The removed process runtime does not
  come back under this ADR.
- Runtime availability and API stability are tracked separately. Docs,
  release notes, and `:plugin list` must say which one a build provides.

### Consequences

- Good, because plugin bugs and API awkwardness surface with real users
  while breaking changes are still cheap.
- Good, because the editor core and the plugin API stop sharing one vague
  "experimental" label.
- Bad, because the default binary grows (see baseline below) and every user
  carries the Wasmtime supply-chain surface.
- Bad, because plugins written against the experimental API can break
  between releases. Changelog notes and a frozen conformance suite are the
  mitigation, not a compatibility promise.
- Neutral, because macOS process sandboxing still has no Landlock equivalent.
  That gap is unchanged by this decision.

### Confirmation

The flip PR confirms the runtime-availability part of this decision by
removing the CI guard that asserts the default build excludes Wasmtime,
keeping explicit WASM and conformance checks in the main suite, keeping a
no-WASM opt-out check, rerunning the baseline measurement below on the
flipped builds, and smoke-testing the `wasm-trim` example (`:trim.trim`) from
both a release archive and a Cargo install. It also updates all stale
runtime-status documentation listed in Phase 1 below and adds the
Experimental API label to `:plugin list`.

## Implementation roadmap

The plan is ordered so packaging work does not wait on API design, while API
changes wait for one design decision record. Each phase ships in a separate
PR unless noted. Phase 1 and the coordinated Phase 2 revision described in
`docs/design/plugin-contract.md` are implemented; Phase 3 and Phase 4 remain
open. Per-item status is below; mark an item `done in <hash>` once its
acceptance condition holds.

### Phase 1: default-on packaging and supply chain

- Flip `wasm` to default in `crates/kawi/Cargo.toml` and keep
  `--no-default-features` as the opt-out.
- Update runtime-status text in `README.md`, `docs/help/plugins.md`,
  `docs/help/plugin-authoring.md`, and `docs/design/plugin-wasm.md`. Label
  the plugin API as Experimental in `:plugin list`; the runtime column alone
  does not distinguish runtime availability from API stability.
- Update CI in one pass: declare which package owns the default feature, keep
  explicit WASM and conformance checks plus a no-WASM opt-out check, and do
  not rely on `cargo test -p kawi-plugin` enabling `wasm` by itself.
- Record the Wasmtime maintenance policy before the flip: update cadence,
  advisory response, `cargo deny` and `cargo vet` expectations, and
  replacement of the current blanket exemptions.
- Managed plugin installation and updates remain the explicit trust decision.
  Local development plugins keep loading from the development directory with
  a warning.

### Phase 2: contract design before Experimental revisions

Write one design ADR before changing the contract. Decisions that would
otherwise be made accidentally inside implementation PRs:

- Canonical schema source. WIT can be canonical, but capability mapping,
  maturity metadata, and API signatures need generated or checked
  representations. Capability and maturity cannot always be inferred from
  interface names. Remove mirror definitions only once generation replaces
  them.
- Execution model for async streams and cancellation, including Wasmtime
  async support, the worker and host bridge changes, and how job and task
  streams terminate.
- UI concurrency model: ownership, focus, cancellation, and routing for
  concurrent per-plugin UI handles, including how `prompt`, `picker`, and
  `overlay` share the surface.
- Plugin storage lifecycle: location, quota, cleanup on uninstall, secrets,
  and migration.
- Resource limits beyond the existing memory, table, stack, call deadline,
  queue, and TCP caps: decide whether CPU, process count, and storage quotas
  are requirements or documented bounds.
- Compatibility policy for Experimental API revisions. Versioned imports
  reject older components today, so decide the rebuild or transition window
  before each contract revision.

Implement contract changes in the agreed order. Do not treat storage, typed
errors and arguments and messages, async streams, and UI handles as four
independent breaking revisions unless the design ADR chooses that.

### Phase 3: trust and platform parity

- Verify signed releases at install. No signing or provenance verification
  exists today; install verifies the artifact checksum and pins a commit in
  the lockfile.
- Decide whether macOS gets an equivalent sandbox boundary or whether the
  documented gap is accepted. If accepted, state the residual risk in help.
- The update prompt already compares added and widened capability scopes in
  `plugin_manager/plan.rs` and prompts once. Showing the changed scope values
  in the prompt is optional polish, not new policy.

Phase 3 implementation status, last updated 2026-12-21:

- P3.1 (done in `79f489b1`, criteria 4 and 7): Verify signed releases at
  install. Install and update verify a GitHub-verified annotated release tag,
  reject missing or invalid signatures before download, and record the tagger
  identity as `signer` in the lockfile.
- P3.2 (done in `d1d33e52`, `e72f31c4`, and `424e4ad2`, criterion 7): Accept
  the macOS process sandbox gap. The WebAssembly sandbox stays the plugin
  security boundary. `process.spawn` trusts the spawned program: Linux Landlock
  limits its filesystem and executable access when available, and macOS has no
  equivalent boundary. Apple deprecated the Seatbelt `sandbox-exec` and
  `sandbox_init` interfaces in favor of App Sandbox, which requires an entitled
  app bundle and does not cover arbitrary child processes. Help and
  `kawi doctor` state the residual risk. `task.run` runs user-configured tasks
  outside the plugin process sandbox on every platform.
- P3.3 (open, optional): Show changed scope values in the update prompt. Not
  required for stabilization; done when the prompt lists added and widened
  scope values.

### Phase 4: stabilization enablement

These are prerequisites for the stabilization criteria, not work started
after the criteria pass:

- Non-Rust SDK and shared conformance kit.
- External plugin dogfooding with named maintainers, install and update
  path, and defect tracking through at least one release cycle.
- Security review and threat model for the default-on runtime and plugin
  install/update trust path.
- Size and startup regression budget in CI.
- Compatibility and deprecation policy and its conformance tests.

Phase 4 implementation status, last updated 2026-12-21.

Phase 4 is postponed while `docs/design/rust-sdk-roadmap.md` hardens the Rust
path first. The items stay open as stabilization prerequisites. Compatibility
version rules are pulled into that roadmap; its full deprecation policy stays
here.

- P4.1 (deferred, criterion 5): Non-Rust SDK and shared conformance kit. Done
  when a non-Rust SDK passes the shared conformance kit.
- P4.2 (deferred, criterion 6): External plugin dogfooding. Done when several
  external plugins with named maintainers have been used daily through a
  release cycle without trap, quota, or sandbox-escape problems.
- P4.3 (deferred, criterion 7): Security review and threat model. Done when a
  security review of the default-on runtime and install/update trust path is
  complete, including the Wasmtime update and advisory policy and the
  resource-limit bounds.
- P4.4 (deferred, criterion 8): Size and startup regression budget in CI. Done
  when CI enforces a binary size and startup regression budget.
- P4.5 (deferred, criterion 9): Compatibility and deprecation policy with
  conformance tests. Done when a written policy exists with conformance tests
  for its supported path.

## Stabilization criteria

The plugin API may be declared stable only when a superseding ADR records
all of the following:

1. One registry defines host methods, events, capabilities, and import rules,
   with parity generated or enforced by the build rather than by review.
2. Plugin storage, typed errors, typed command arguments, and typed UI
   messages have shipped as Experimental revisions with conformance coverage.
   Storage has a documented lifecycle and quota policy.
3. Async streams replace job/task `poll()`, and UI handles are concurrent
   per plugin instead of global singletons. Cancellation and deadlines are
   covered by conformance tests.
4. Signed releases are verified at install, and update-time prompts continue
   to show added or widened capability scopes with tests. The scope-diff
   prompt already shipped.
5. A non-Rust SDK passes the shared conformance kit.
6. Several external plugins have been used daily through a release cycle
   without trap, quota, or sandbox-escape problems.
7. A security review of the default-on runtime and install/update trust path
   is complete, including the Wasmtime update and advisory policy and the
   resource-limit bounds.
8. The binary size and startup cost of default-on are accepted in the flip
   PR, with a CI regression budget in place.
9. A compatibility and deprecation policy for Experimental API revisions
   exists, with conformance tests for its supported path.

## More Information

- `docs/design/plugin-wasm.md`: runtime, limits, network policy, rollout.
- `docs/help/plugins.md`, `docs/help/plugin-authoring.md`, and
  `docs/help/plugin-capabilities.md`: user-facing and author documentation.
- `docs/design/plugin-reapproval.md`: earlier per-capability re-approval
  design, superseded by the install-time trust model. Update-time scope checks
  already exist in `crates/kawi/src/plugin_manager/plan.rs`; do not revive
  per-capability approvals.
- `docs/design/rust-sdk-roadmap.md`: Rust SDK hardening order and stress plugin
  plan that runs while Phase 4 is postponed.
- `crates/kawi/src/plugin_manager/plan.rs` and `prompt.rs`: update-time
  added and widened scope check and prompt.
- `.github/workflows/ci.yml` and `.github/workflows/release.yml`: current
  WASM gating and packaging.

## Baseline measurements

Measured 2026-12-19 on commit `1896d569` before any default-on change.
Host: Linux 7.2.14-arch1-1 x86_64, AMD Ryzen 3 7320U (8 threads), 7 GiB RAM.
Toolchain: rustc 1.100.0. Builds: `cargo build --release --locked -p kawi`,
with and without `--features wasm`, same profile and flags.

| Metric | Default build | WASM build | Delta |
| --- | --- | --- | --- |
| Binary size | 60,512,560 B (57.7 MiB) | 87,255,728 B (83.2 MiB) | +26,743,168 B (+25.5 MiB, +44.2%) |
| Unique normal-mode packages (`cargo tree --prefix none`, name@version) | 182 | 259 | +77 |
| Startup to first terminal output | 119.6 ms median | 123.5 ms median | +3.9 ms median |

Startup method: for each build, launch the editor in an 80x24 pty on a
one-line `test.rs`, with a fresh `HOME` and XDG directories per run so no
session state leaks between runs, and stop the clock at the first bytes the
editor writes. Two warmup runs per build were discarded. Then 20 alternating
pairs (default, WASM, default, WASM) were measured on the same machine.
Default: min 110.1 ms, mean 120.2 ms, max 133.7 ms. WASM: min 111.1 ms,
mean 124.4 ms, max 135.0 ms. The ranges overlap, so the startup delta is
within run-to-run noise on this machine. The size and package deltas are not.

Limits of these numbers: one machine, one session, warmed page cache, no
plugins installed, and first output is not full interactive readiness. They
are a paired before snapshot for the flip PR, not a cross-machine claim.
The flipped measurements below use the same method.

## Flipped measurements

Measured 2026-12-19 on commit `28f4a91b` after the flip. Host and toolchain
match the baseline. Builds: `cargo build --release --locked -p kawi` and
`cargo build --release --locked -p kawi --no-default-features`, same profile
and flags.

| Metric | Default build | No-WASM build | Delta |
| --- | --- | --- | --- |
| Binary size | 87,216,048 B (83.2 MiB) | 60,471,536 B (57.7 MiB) | -26,744,512 B (-25.5 MiB, -30.7% of default) |
| Unique normal-mode packages (`cargo tree --prefix none`, name@version) | 259 | 182 | +77 |
| Startup to first terminal output | 120.6 ms median | 122.6 ms median | +2.0 ms median |

Default: min 115.5 ms, mean 121.5 ms, max 130.5 ms. No-WASM: min 115.8 ms,
mean 124.0 ms, max 145.3 ms. A repeat run put the medians at 117.9 ms and
117.2 ms, so the startup delta is still within run-to-run noise. The size and
package deltas are not.

The package counts match the baseline groups exactly; the default build now
carries the 77 WASM-only packages, and the opt-out build avoids them.
