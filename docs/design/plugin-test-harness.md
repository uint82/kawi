# Headless plugin test harness

Status: Proposed, 2026-12-31. Design proposal for the test harness in R3 of
`docs/design/rust-sdk-roadmap.md`. It changes no WIT or SDK and is reviewed at
the forcing-wave go/no-go; implementation starts with R3 after a go.

## Context and Problem Statement

A plugin author can run Rust unit tests with `cargo test`, build a component
with `kawi plugin build`, and inspect its imports with `kawi plugin inspect`.
Testing what the component does against Kawi still requires starting Kawi,
placing the plugin in the development directory, and triggering it by hand.

The repository already has scripted hosts in
`crates/kawi-plugin/tests/conformance/harness/` and in
`crates/kawi/src/app/plugin/tests/`. The first drives fixed conformance
scenarios with hand-written expectations; the second starts the real editor.
Neither can load an arbitrary plugin project through a small public workflow,
and neither ships in the authoring path.

The release boundary also matters. Only `kawi-plugin-sdk` is published.
`kawi-plugin` and its internal dependencies are workspace crates. A harness
crate that depends on the real runtime cannot be used from a crates.io plugin
unless the runtime crates are published too, and a harness that reimplements
the host would drift from Kawi's capability, limit, and protocol behavior.

The harness therefore needs to reuse the real runtime inside Kawi, remain
outside the SDK, and stay small enough that plugin authors do not learn a
second editor model.

## Goals

- Load one plugin project, its manifest, and its built component into a headless
  test host using the real catalog, manifest, and component-loading checks.
- Activate the plugin, invoke commands, deliver events and callbacks, and
  return scripted host replies while capturing every host request.
- Assert results, RPC errors, capability denials, load failures, delivery
  outcomes, and the exact host calls that were made or not made.
- Grant declared capabilities and scopes by default, and let a test remove a
  capability to exercise denial through the real capability registry.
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
- Real external commands, child processes, or network access. Process behavior
  is exercised by scripted replies; runtime enforcement stays in the existing
  conformance and app suites.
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
where practical and replace only the external boundary. Kawi keeps the real
component loader, capability policy, limits, and error normalization; the
editor that answers host requests is the boundary to replace.

## Options considered

| Option | What it provides | Decision |
| --- | --- | --- |
| `kawi plugin test` with JSON cases | Runs the real host in the installed CLI and reads case files from the plugin project | Chosen |
| Published helper crate for `cargo test` | Native Rust assertions against a test host | Rejected |
| Feature in `kawi-plugin-sdk` | Test helpers next to the plugin types | Rejected |
| Helper crate that drives a Kawi child process | Rust test API without runtime crate dependencies | Rejected |
| Real `App` integration tests in the plugin | Highest fidelity | Rejected |

A helper crate has the better assertion ergonomics, but a crate that reuses
`kawi-plugin` cannot be published without also publishing the runtime dependency
chain. Publishing those crates and the harness is larger than this R3 slice,
and puts Wasmtime into every plugin's test build. A host-free reimplementation
would drift from Kawi and duplicate security behavior. Publishing a small
client crate to speak to a host subprocess still adds a protocol, two
components, and a second release artifact; it is not the smaller option.

`kawi-plugin-sdk` targets the guest side and is consumed by components built
for `wasm32-wasip2`. Host runtime dependencies do not belong in its feature
graph. Duplicating the host in the SDK has the same drift problem.

The real `App` harness already exists for Kawi's tests. It needs editor setup
and UI state and is too large and brittle for an author-facing smoke or
behavior test. The headless harness should make author tests fast; repo tests
can continue to use the real app where it matters.

JSON is chosen over TOML for case files because test values are protocol
values. They include `null` and tagged variants such as `{ "text": "(" }`.
Adding a conversion layer would create a second value format to document and
keep in sync.

## Decision

Add a `kawi plugin test [directory] [--no-build]` command. It builds through
the existing build path by default, then runs every `tests/*.json` case in the
plugin project against fresh headless hosts. `--no-build` tests the manifest
and component already on disk, for cases that check broken hashes, bad
components, or failure paths. Like `build` and `inspect`, the command needs
the `wasm` feature.

Use one JSON case per file. The file name stem is the default test name. Each
case starts a new plugin instance with a fresh temporary workspace, config,
home, and plugin data directory, loads only the plugin project under test,
grants its declared capabilities at their declared scopes except network,
activates it, and runs its steps in order. Cases run sequentially and report
one summary at the end.

The test host is the real `PluginHost`, `CapabilityRegistry`, manifest loader,
and WASM runtime. It does not implement editor methods. Every allowed host
request must be answered by the case's scripted replies. A request with no
scripted reply fails the case with the method and parameters and is answered
with an internal error so the plugin unwinds. Denied requests are answered with
the real `CAPABILITY_DENIED` error and need no reply. Scripted replies that are
not consumed fail the case, catching stale scripts and misspelled methods.

## Test file shape

The exact field names settle during implementation. The proposed case shape is:

```json
{
  "name": "stale edit is reported and not retried",
  "replies": {
    "editor.get_state": [{ "ok": { "buffer": 1, "revision": 7, "text": "old\n" } }],
    "editor.apply_edit": [
      { "error": { "code": "STALE_REVISION", "message": "buffer changed" } }
    ]
  },
  "steps": [{
    "invoke": "replace",
    "args": [{ "text": "(" }],
    "expect": { "error": { "code": "STALE_REVISION" } }
  }],
  "requests": [
    "editor.get_state",
    { "method": "editor.apply_edit", "params": { "buffer": 1, "revision": 7 } }
  ]
}
```

- `name` is optional. Unknown fields are errors.
- `revoke` optionally lists declared capabilities to remove before startup.
  Tests cannot grant capabilities the manifest does not declare.
- `replies` maps a host method to a FIFO queue of replies. Each reply has either
  `ok` with a JSON value, including `null`, or `error` with an existing error
  code name or number, an optional message, and optional data. The harness
  lowers them through the same protocol types as real host replies.
- `steps` is an ordered list of actions:
  - `invoke` runs a command with optional arguments and a context merged over a
    neutral default. `expect` matches the result exactly or matches an error by
    code and optional message or capability. A missing `expect` only requires
    completion without a transport failure.
  - `event` delivers a lifecycle event with a payload and expects the host's
    delivery outcome, such as queued, not subscribed, denied, or overflow.
  - `callback` delivers a typed callback in its normal JSON variant shape
    (timer, autocmd, or process job) and expects a delivery outcome.
- `requests` asserts the full ordered list of host requests for the case,
  including startup calls and denied calls. An entry is a method name or an
  object with optional exact parameters and a `denied` flag. Additional or
  missing calls fail.

The values in arguments, payloads, replies, results, and requests use the
existing host JSON encoding and WIT types. The harness does not define a
second schema for Kawi values. Symbolic error names come from the existing error
table, which also accepts numeric codes, rather than a hand-written list.

Example capability test:

```json
{
  "name": "denied write does not apply an edit",
  "revoke": ["editor.write"],
  "replies": {
    "editor.get_state": [{ "ok": { "buffer": 1, "revision": 7, "text": "old\n" } }]
  },
  "steps": [{
    "invoke": "replace",
    "args": [{ "text": "(" }],
    "expect": { "error": { "code": "CAPABILITY_DENIED" } }
  }],
  "requests": [
    "editor.get_state",
    { "method": "editor.apply_edit", "denied": true }
  ]
}
```

Denial checks the real grant and command gate. The denied request is still
recorded, so a test can distinguish "never asked to write" from "asked and was
denied" without simulating editor state.

## Determinism and failures

Each action must finish before the next one starts. Invocations already return a
completion result. Events and callbacks return a queueing outcome, so the host
gets a worker barrier: an internal command that completes after all earlier
notifications, callbacks, and host replies have been processed. The harness
waits on that barrier instead of sleeping or waiting for arbitrary host calls.
The barrier is a runtime mechanism with its own ordering and shutdown tests, not
a new guest API.

A case fails cleanly on a malformed file, unknown field, unknown capability or
error name, load or activation failure, unscripted request, leftover reply,
mismatched result, error, or request list, timeout, trap, or worker shutdown.
Failures name the file, case, step, and method involved, show expected and actual
values, and include recent plugin logs and status when relevant. The runner
stops a case at the first failing step, prints the remaining cases' results,
and exits nonzero if any failed.

The test host isolates external effects: it writes only to temporary
directories, does not read the user's Kawi config or installed plugins, denies
network access, and never executes process requests (scripted replies stand in
for them). WASM filesystem, capability, import, memory, and timeout enforcement
still run through the real runtime. Network and process tests stay in the
internal conformance suite, where they can use controlled fixtures and the
existing sandbox setup.

## Implementation shape

The generic scripted-host core is a reusable module in `kawi-plugin`, not a
published crate or an SDK feature. It owns single-plugin loading, the temporary
environment, capability setup and revocation, the event driver, scripted
replies, request recording, activation, waiting, and the worker barrier. The
CLI owns build selection, JSON case loading, output, and exit status.

`crates/kawi-plugin/tests/conformance/harness/` becomes a thin scenario layer
over that core. Its fixed manifests, policies, fuzzy and surround scripts,
network fixtures, and expected tables stay in the test suite. This gives the
core two consumers and preserves the safety coverage instead of leaving two
independent host drivers.

No WIT, SDK, manifest, or installed-plugin format changes. `kawi plugin test`
is additive to the plugin CLI and its generated project.

## Implementation slices

Each slice is one branch from `main`, merged before the next slice starts.

1. **Shared scripted host core.** Add the worker barrier, single-plugin loader,
   temporary environment, scripted-reply queue, request log, and lifecycle to
   the reusable `kawi-plugin` module, with unit and integration tests for
   ordering, denial, unexpected requests, and shutdown. Wrap the conformance
   harness around it without changing any conformance scenario or expectation.
2. **Headless test command.** Add the JSON case model and strict parser, default
   build and `--no-build`, case isolation, invoke, event, and callback steps,
   assertions, timeouts, and actionable reporting. Add CLI tests using existing
   fixture components for success, RPC error, load failure, capability denial
   with no allowed write, event and callback delivery, scripted replies,
   malformed input, timeout, and trap.
3. **Template, release check, and guide.** Add one smoke case to the scaffold,
   test the generated project through `kawi plugin test` for both local and
   published SDK paths, and make the published-scaffold workflow verify the
   generated test. Update the CLI usage and add the test section to
   `docs/help/plugin-authoring.md` covering the workflow, file shape, scripted
   replies, denials, errors, events and callbacks, limitations, and the split
   between unit tests and contract tests.
4. **Example patterns.** Add a small number of author-facing cases to
   `examples/plugins/fuzzy-finder`, `surround`, and `git-gutter` for the
   patterns authors copy: scripted process jobs and overlay replies, stale and
   denied edits, timers or callbacks, and buffer events. Run these cases in CI
   after the existing example builds. Do not move the forcing-wave conformance
   or app tests.

## Done when

A newly scaffolded plugin contains a test that passes with `kawi plugin test`
using the published SDK, and an author can test command invocation, scripted
host replies, captured requests, capability denial, errors, events, callbacks,
and load failures without starting Kawi. Failures point at the case and value
that differs, the conformance suite still passes through the shared host core,
and no new crate is published to make the workflow work.

## References

- [Testing components with Wasmtime](https://component-model.bytecodealliance.org/running-components/wasmtime.html)
- [VS Code extension testing](https://code.visualstudio.com/api/working-with-extensions/testing-extension)
- [Extism testing](https://extism.org/docs/concepts/testing)
- [Fakes and test doubles](https://abseil.io/resources/swe-book/html/ch13.html)
- [Contract tests](https://martinfowler.com/bliki/ContractTest.html)
