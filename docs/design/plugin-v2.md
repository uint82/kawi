# Plugin system v2 direction

Status: Accepted, 2026-12-19. This ADR supersedes the rollout stance in
`docs/design/plugin-wasm.md` (plugins remain a frozen escape hatch until 1.0).
The runtime safety design in that document stays in force until a later ADR
supersedes specific parts of it. Implementation of this decision follows in
separate PRs; this ADR records the direction only.

## Context and Problem Statement

`kawi:plugin@0.13.0` is frozen and the WASM runtime is opt-in
(`--features wasm`). The process runtime was removed, so WASM components are
the only plugin runtime. CI asserts that the default build contains no
Wasmtime.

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

No change. The contract stays at 0.13.0 and the attack and maintenance
surface of the default binary stays small.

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
- The contract stays frozen at `kawi:plugin@0.13.0` until a deliberate
  experimental revision supersedes it. Default-on changes packaging, not the
  contract.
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

The follow-up flip PR confirms this decision by: removing the CI guard that
asserts the default build excludes Wasmtime, making the WASM tests blocking
in the main suite, rerunning the baseline measurement below on the flipped
builds, and smoke-testing the `wasm-trim` example (`:trim.trim`) from both a
release archive and a Cargo install.

## Stabilization criteria

The plugin API may be declared stable only when a superseding ADR records
all of the following:

1. One registry defines host methods, events, capabilities, and import rules,
   with parity enforced by the build rather than by review.
2. Plugin storage, typed errors, typed command arguments, and typed UI
   messages have shipped as experimental revisions with conformance coverage.
3. Async streams replace job/task `poll()`, and UI handles are concurrent
   per plugin instead of global singletons.
4. Update-time grant diffs prompt only for added or widened scopes, and
   signed releases are verified at install.
5. A non-Rust SDK passes the shared conformance kit.
6. Several external plugins have been used daily through a release cycle
   without trap, quota, or sandbox-escape problems.
7. The binary size and startup cost of default-on are recorded and accepted
   in the flip PR.

## More Information

- `docs/design/plugin-wasm.md`: runtime, limits, network policy, rollout.
- `docs/help/plugins.md` and `docs/help/plugin-capabilities.md`: user-facing
  plugin and host API documentation.
- `docs/design/plugin-reapproval.md`: earlier per-capability re-approval
  design, superseded by the install-time trust model and relevant again
  under criterion 4.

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
Rerun the same method on the flipped builds and record the delta there.
