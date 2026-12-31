# Headless plugin test harness

Status: Proposed, 2026-12-31. Design proposal for the test harness in R3 of
`docs/design/rust-sdk-roadmap.md`. It changes no WIT or SDK and is reviewed at
the forcing-wave go/no-go; implementation starts with R3 after a go.

## Context and Problem Statement

A plugin author can run Rust unit tests with `cargo test`, build with
`kawi plugin build`, and inspect imports with `kawi plugin inspect`. Testing
against Kawi still means starting the editor, installing the plugin, and
triggering it by hand.

Scripted hosts exist in `crates/kawi-plugin/tests/conformance/harness/` and
`crates/kawi/src/app/plugin/tests/`: one drives fixed scenarios, one starts the
real editor. Neither gives authors a small workflow for any plugin project.

Only `kawi-plugin-sdk` is published. `kawi-plugin` and its dependencies are
workspace crates, so a harness crate cannot reuse the runtime from crates.io
unless they are published too, and a reimplemented host would drift. The
runtime must stay inside Kawi with a small author-facing surface.

## Goals

- Load one plugin project, its manifest, and its built component into a headless
  test host using the real catalog, manifest, and component-loading checks.
- Activate the plugin, invoke commands, and let a test release scripted replies
  and process output while an interactive command keeps running.
- Assert results, RPC errors, capability denials, load failures, delivery
  outcomes, and the host calls made or not made at each step.
- Grant declared capabilities and scopes by default, except network which is
  always denied, and let a test revoke a capability to exercise denial through
  the real capability registry.
- Run from a plugin project with one mechanism, without publishing a new
  runtime crate or changing the SDK.
- Fail deterministically, without sleeps or polling guesses, and report the
  file, case, step, expected value, actual value, and relevant plugin output.
- Reuse the conformance harness mechanisms instead of adding a parallel mock
  host.

## Non-goals

- Running the real editor, an `App`, buffers, windows, keymaps, or UI layout.
  Tests supply the host replies they depend on.
- Providing canned editor state or default success replies for Kawi methods.
- Real external commands, child processes, or network access. Scripted jobs
  supply controlled output and status without spawning a process; network is
  always denied. Runtime enforcement stays in the existing suites.
- A general scripting language, loops, fixtures for arbitrary files, snapshots,
  property-based testing, or parallel test execution.
- Replacing Rust unit tests for pure plugin logic.
- Testing the LSP protocol or other plugin transports. WASM is the only runtime.
- Migrating the existing conformance scenarios or app tests to the author
  harness. They cover more behavior than an author needs.
- Auditing every editor or install error. R3 tracks that separately; the
  harness only has to make its own failures actionable.

## What other test harnesses do

Wasmtime component tests call a real component's exports from a native test,
and Extism's `xtp` runs a test plugin against the real runtime with mock host
functions. VS Code runs extension tests in a real extension host without
simulating its UI. Test-double guidance agrees: keep the real implementation
where practical and replace only the external boundary. Async test guidance
adds that the test should control event timing, not sleep and hope. Kawi keeps
the real component loader, capability policy, limits, and error normalization;
the editor that answers host requests is the boundary to replace.

## Options considered

| Option | What it provides | Decision |
| --- | --- | --- |
| `kawi plugin test` with JSON cases | Runs the real host in the installed CLI and reads case files from the plugin project | Chosen |
| Published helper crate for `cargo test` | Native Rust assertions against a test host | Rejected |
| Feature in `kawi-plugin-sdk` | Test helpers next to the plugin types | Rejected |
| Helper crate that drives a Kawi child process | Rust test API without runtime crate dependencies | Rejected |
| Real `App` integration tests in the plugin | Highest fidelity | Rejected |

A helper crate has better assertion ergonomics, but a crate that reuses
`kawi-plugin` cannot be published without the runtime dependency chain, and it
puts Wasmtime into every plugin's test build. A host-free reimplementation
would drift and duplicate security behavior. A client crate for a host
subprocess adds a protocol, two components, and a release artifact, so it is
not smaller. `kawi-plugin-sdk` is guest-side for `wasm32-wasip2`; host runtime
dependencies do not belong in its feature graph.

The real `App` harness needs editor setup and UI state and is too large and
brittle for an author-facing test. JSON fits protocol values, including `null`
and tagged variants such as `{ "text": "(" }`; TOML would add a second value
format to convert and document.

## Decision

Add a `kawi plugin test [directory] [--no-build]` command. It builds through
the existing path by default, then runs every `tests/*.json` case against fresh
headless hosts. `--no-build` tests the manifest and component on disk, for
cases that check broken hashes, bad components, or failure paths. Like `build`
and `inspect`, the command needs the `wasm` feature.

Use one JSON case per file; the file name stem is the default test name. Each
case starts a new plugin instance with a fresh temporary workspace, config,
home, and plugin data directory, loads only the project under test, activates
it, and runs its steps in order. Declared capabilities are granted at their
scopes unless `revoke` removes them. Network is always denied. Cases run
sequentially and report one summary.

The test host is the real `PluginHost`, `CapabilityRegistry`, manifest loader,
and WASM runtime; it does not implement editor methods. Every case-visible host
request must be answered by scripted replies or, when denied, by the real
`CAPABILITY_DENIED` error. An unscripted request fails the case with the method
and parameters and gets an internal error so the plugin unwinds. Leftover
replies fail the case, catching stale scripts and misspelled methods.

A successful scripted process open registers a job. Runtime `process.poll`,
`process.status`, and `process.cancel` calls are served from job state and are
not request assertions. A plugin's `process.kill` for a running job is also
automatic: it marks the job killed, settles its stream and result, and is
recorded as a case-visible request instead of using `replies`. A job step feeds
stdout or stderr and ends the job with an existing state, so authors do not
script polling or a running job's kill reply.

## Test file shape

The exact field names settle during implementation. The proposed case shape is:

- `name` and `revoke` are optional; unknown fields fail. `revoke` lists declared
  capabilities to remove before startup. Tests cannot grant undeclared ones.
- `replies` maps a host method to a FIFO queue of replies. Each reply has either
  `ok` with a JSON value, including `null`, or `error` with an existing error
  code name or number, an optional message, and optional data. A `hold` key
  delays the reply until a release step names it. Held and immediate replies use
  the same result shape.
- `steps` is an ordered list. Each step ends at a settle point described below.
  - `start` runs a command without waiting for its result, under a handle name.
    `finish` waits for that handle and asserts its result. `invoke` is shorthand
    for a command that must finish before its result is checked.
  - `release` answers a pending held reply by name.
  - `job` sends `output` with `stream`, `data`, and `truncated`, or ends a job
    with `exit` and `state`, `exit_code`, and `signal`.
  - `event` delivers a lifecycle event and `callback` delivers a typed callback
    in its normal JSON variant shape. Each expects the host's delivery outcome.
  - `requests` optionally asserts the case-visible host calls made during that
    step, including the first step's activation calls. An array is exact order;
    `{ "unordered": [...] }` checks a concurrent group in any order. Entries
    are method names or objects with a method, optional `params`, and `denied`.
    A params object matches its listed fields; arrays and scalars match exactly.
    Denied calls are recorded.

The values in arguments, payloads, replies, results, and requests use the
existing host JSON encoding and WIT types; the harness defines no second value
schema. Symbolic error names come from the existing error table, which also
accepts numeric codes rather than a hand-written list.

The fuzzy finder's type, results arrive, Press Enter flow uses held replies and
a scripted job:

```json
{
  "name": "typing filters files and Enter opens the match",
  "replies": {
    "command.register": [{ "ok": { "id": "find-files", "name": "fuzzy-finder.find-files", "title": "Find Files", "description": "Find workspace files by name", "aliases": [] } }],
    "keymap.set": [{ "ok": { "mode": "normal", "keys": "<leader>pf", "command": "fuzzy-finder.find-files", "description": "Find Files" } }],
    "process.open": [{ "ok": { "job": 1 } }],
    "ui.overlay_open": [{ "ok": { "overlay": 7, "width": 60, "height": 12 } }],
    "ui.overlay_update": [{ "ok": null }, { "ok": null }, { "ok": null }],
    "ui.overlay_wait": [
      { "hold": "type", "ok": { "kind": "paste", "value": "beta" } },
      { "hold": "enter", "ok": { "kind": "key", "value": { "key": { "kind": "enter" }, "modifiers": [] } } }
    ],
    "ui.overlay_close": [{ "ok": null }],
    "buffer.open": [{ "ok": { "buffer": 2, "revision": 1, "path": "$WORKSPACE/beta.txt", "language": null, "modified": false, "text": null } }],
    "window.list": [{ "ok": [{ "window": 9, "buffer": 2, "active": false, "width": 80, "height": 24 }] }],
    "window.focus": [{ "ok": null }]
  },
  "steps": [
    { "start": "find-files", "handle": "finder", "requests": { "unordered": ["command.register", "keymap.set", "process.open", "ui.overlay_open", "ui.overlay_wait"] } },
    { "release": "type", "requests": [{ "method": "ui.overlay_update", "params": { "title": "Find Files: beta" } }, "ui.overlay_wait"] },
    { "job": 1, "output": { "stream": "stdout", "data": "alpha.txt\u0000beta.txt\u0000", "truncated": false }, "requests": [{ "method": "ui.overlay_update", "params": { "lines": [{ "spans": [{ "text": "beta.txt", "style": null }] }] } }] },
    { "job": 1, "exit": { "state": "exited", "exit_code": 0, "signal": null }, "requests": ["ui.overlay_update"] },
    { "release": "enter", "requests": [{ "method": "buffer.open", "params": { "path": "$WORKSPACE/beta.txt" } }, "window.list", "window.focus", "ui.overlay_close"] },
    { "finish": "finder", "expect": { "ok": null } }
  ]
}
```

`start` lets the finder stay open while the case types, streams files, ends the
process, and presses Enter. `finish` checks the command result after cleanup.
The first update has no lines, the output update only the match, and the exit
update the complete status.

Example capability test:

```json
{
  "name": "denied write does not apply an edit",
  "revoke": ["editor.write"],
  "replies": { "editor.get_state": [{ "ok": { "buffer": 1, "revision": 7, "text": "old\n" } }] },
  "steps": [{
    "invoke": "replace", "args": [{ "text": "(" }],
    "expect": { "error": { "code": "CAPABILITY_DENIED" } },
    "requests": ["editor.get_state", { "method": "editor.apply_edit", "denied": true }]
  }]
}
```

Denial checks the real grant and command gate. The denied request is recorded,
so a test can distinguish "never asked to write" from "asked and was denied"
without simulating editor state.

## Determinism and failures

No step uses sleeps. After each step the harness lets the guest run until it
settles: the invocation finishes or waits for scripted input with no
immediately answerable host request. A pending future is not enough: the
finder's deferred filter wakes itself and returns pending while it still has
work, so settling needs a runtime-observed wait on the harness. A worker
barrier cannot serve as settle because an interactive invocation owns the
worker until it returns. Events and callbacks run only without an active
invocation; an `event` or `callback` step between `start` and `finish` fails,
not queues.

A case fails cleanly on malformed input, unknown field, capability or error
name, load or activation failure, unscripted request, unknown release, leftover
reply or job event, unfinished invocation, mismatched result, error, or request
list, timeout, trap, or worker shutdown. Failures name file, case, step, and
method, show expected and actual values, and include recent logs and status. The
runner stops at the first failing step, reports remaining cases, and exits
nonzero.

The test host isolates external effects: it writes only to temporary
directories, does not read the user's Kawi config or installed plugins, denies
network access, and never executes process requests. WASM filesystem,
capability, import, memory, and timeout enforcement still run through the real
runtime. Network and real process tests stay in the internal conformance suite,
where they can use controlled fixtures and the existing sandbox setup.

## Implementation shape

The generic scripted-host core is a reusable module in `kawi-plugin`, not a
published crate or SDK feature. It owns single-plugin loading, the temporary
environment, capability setup and revocation, the event driver, held replies,
scripted jobs, request recording, settle observation, activation, and shutdown.
The CLI owns build selection, JSON loading, output, and exit status.

`crates/kawi-plugin/tests/conformance/harness/` becomes a thin scenario layer
over it; fixed manifests, policies, scripts, network fixtures, and expectations
stay in the test suite. This gives the core two consumers and preserves safety
coverage instead of keeping two host drivers.

No WIT, SDK, manifest, or installed-plugin format changes. `kawi plugin test`
is additive to the plugin CLI and its generated project.

## Implementation slices

Each slice is one branch from `main`, merged before the next slice starts.

1. **Shared scripted host core.** Prototype settle detection first: filter a
   fuzzy finder candidate list over several polls, ending the step only after
   the last one. If runtime-observed waiting is unreliable, stop and revise
   before the rest of slice 1. Then add settle observation, held replies,
   scripted jobs and streams, single-plugin loading, temporary environment,
   request log, and lifecycle to `kawi-plugin`. Test hold and release, job
   output, kill, exit, denial, unexpected requests, and shutdown. Wrap
   conformance unchanged; confirm a weakened denial fails it.
2. **Headless test command.** Add the JSON case model and strict parser, default
   build and `--no-build`, case isolation, `start`, `finish`, `invoke`,
   `release`, `job`, `event`, and `callback`, ordered and unordered per-step
   assertions, timeouts, and reporting. CLI tests use existing fixtures and a
   streaming fixture for success, RPC errors, load failures, denied writes,
   held replies, concurrent requests, job output and exit, events and callbacks,
   malformed input, bad releases, leftovers, timeout, and trap.
3. **Template, release check, and guide.** Add a smoke case to the scaffold,
   test it through `kawi plugin test` for local and published SDK paths, and
   verify it in the published-scaffold workflow. Update CLI usage and the test
   section of `docs/help/plugin-authoring.md` for workflow, file shape, held
   replies, jobs, denials, errors, events, callbacks, limitations, and where
   unit tests end and contract tests begin.
4. **Optional examples.** Not required for R3. Add cases to
   `examples/plugins/fuzzy-finder`, `surround`, and `git-gutter` for job streams,
   held replies, stale and denied edits, timers, and buffer events, then run
   them in CI after existing builds.

## Done when

A newly scaffolded plugin contains a test that passes with `kawi plugin test`
using the published SDK, and an author can test command invocation, held
replies, concurrent requests, job streams, capability denial, errors, events,
callbacks, and load failures without starting Kawi. Failures point at the case
and value that differs, the conformance suite still passes through the shared
host core, and no new crate is published to make the workflow work.

## References

- [Testing components with Wasmtime](https://component-model.bytecodealliance.org/running-components/wasmtime.html)
- [VS Code extension testing](https://code.visualstudio.com/api/working-with-extensions/testing-extension)
- [Extism testing](https://extism.org/docs/concepts/testing)
- [Fakes and test doubles](https://abseil.io/resources/swe-book/html/ch13.html)
- [Contract tests](https://martinfowler.com/bliki/ContractTest.html)
- [Eradicating non-determinism in tests](https://martinfowler.com/articles/nonDeterminism.html)
