# Plugin safety audit

Status: Proposed, 2026-12-24. R2 of `docs/design/rust-sdk-roadmap.md`.

## Problem

Safety coverage is spread across the conformance suite, app integration tests,
unit tests, and fuzz targets. The conformance coverage check in
`crates/kawi-plugin/tests/conformance/scenario/coverage.rs` ensures that every
host method and event has a scenario or an entry in `UNCOVERED_METHODS` or
`UNCOVERED_EVENTS`. An entry names another suite, but not the test that proves
a denied path, a scope boundary, or that a rejected call had no effect. Nothing
checks that the named test still exists or still covers the claim.

That makes a passing allowed test look like safety coverage even when the
denial or call-time guard is missing. R2 traces each claim to evidence, records
missing evidence as a gap, and closes the gaps. It does not add features or
redesign the sandbox.

## Basis

The audit follows common access-control and WASM sandbox practice:

- Expected decisions come from the contract and grants, not from current
  implementation output.
- Test the allowed control and the denial for the same operation. On denial,
  assert the documented error and no side effect.
- Keep one trusted check at the host boundary. Guest values are untrusted
  input, including host method arguments and WASI calls.
- Treat resource exhaustion, blocked host waits, and stale concurrency state as
  safety failures, not only permission failures.
- Record accepted limits in writing and test the part the host can enforce.

The references below cover the external guidance used for these rules.

## Scope

In scope:

- Load checks: manifest component path, hash binding, contract version, import
  policy, linked interfaces, WASI preopens, and network policy.
- Call checks: method and event capabilities, command requirements, path,
  command, host, task, and editor-command scopes, revision checks, UI handle
  ownership and focus, config and diagnostics ownership, and cross-plugin
  isolation.
- Limits and failure isolation: component, memory, table, stack, payload,
  output, queue, handle, timer, diagnostic, connection, byte, child, and task
  caps, deadlines, traps, backoff, recovery, and restart.
- Concurrency and cleanup: editor-loop isolation, bounded queues, blocked or
  slow host calls, revocation, stop, restart, disable, reload, update, and
  cleanup of UI, registrations, jobs, tasks, streams, sockets, and futures.

Out of scope:

- The formal threat model and security review in P4.3.
- New host APIs, capabilities, manifest fields, or contract revisions.
- Changes to the install-time trust model, accepted `process.spawn`
  descendant bound, accepted `task.run` placement, or Wasmtime version.
- Replacing the conformance harness, fuzz setup, or runtime architecture.
- Performance budgets and unrelated refactors.

## Evidence rules

A matrix row is complete only when it has the applicable evidence below.

- Allowed control: a permitted call with valid input succeeds and proves the
  test reaches the route.
- Denied path: a missing, revoked, or out-of-scope grant returns the documented
  error. For a mutating call, the test also proves there was no editor state
  change, queued work, process spawn, file write, network open, or UI change.
  A denied read must not leak protected data.
- Scope boundary: tests cover empty and exact scopes, sibling or prefix
  mismatches, traversal and symlinks, stale revisions, wrong or closed handles,
  and cross-plugin ownership where the surface has them.
- Input edges where the surface accepts them: malformed or truncated bytes,
  invalid UTF-8, NUL, traversal forms, unknown or reused IDs, and duplicate
  close or cancel.
- Event and callback boundary: tests prove capability and subscription
  filtering, queued-event revocation, no re-entry into the editor, and no
  answer to another plugin's prompt.
- Limit and recovery: tests cover the accepted cap, one step over it,
  straddling input where a stream or buffer can cross it, the error returned,
  and a normal call afterwards. Failure tests cover trap, timeout, backoff, the
  fifth strike, counter reset, and recovery in a fresh session.
- Concurrency and cleanup: tests use channels, barriers, hooks, or observable
  events instead of sleeps. They prove the editor keeps responding while a
  guest or host call is blocked, queued work does not run after revocation or
  restart, and cleanup is idempotent and isolated to one plugin.

Expected behavior comes from the contract, generated policy, and accepted docs.
A suite name is a lead, not evidence. Cite the test by name or file and name.
New tests state one claim and use sentence names.

## Test loop

Run the suite that owns the boundary while iterating:

| Boundary | First test |
| --- | --- |
| Guest methods, events, load, WASI, limits | `cargo test -p kawi-plugin --test conformance <filter>` |
| WASM rows and network rows | Add `--features wasm`, or `--features wasm,wasm-test-network` for scripted resolver rows, to the conformance command |
| Policy, scope, path, parser, framing | `cargo test -p kawi-plugin --lib <filter>`; add `--features wasm` for modules behind that feature |
| Editor state, UI, event loop, tasks, cleanup | `cargo test -p kawi --lib app::plugin::<filter>` |
| Fuzz target input | `sh fuzz/run.sh smoke <target>` |

Run the new regression test first and watch it fail for the missing check or
effect. Then run rows that share the parser, cap, handle table, or cleanup
path. A fix to shared enforcement runs every row tied to that path, not only
the new regression test. Use a smoke fuzz target when the fix touches a
target's parsing, policy, framing, or byte accounting.

Before opening a PR, run the required format, lint, and workspace test
commands once. Do not rerun the workspace after every edit; rerun the owning
test until it passes.

## Coverage matrix

`docs/design/plugin-safety-matrix.md` records the audit. It is a review
artifact, not a runtime registry. The canonical method, event, import, and
capability lists stay in generated metadata and policy. Do not add another
runtime table, registry, or test runner.

Rows cover:

- every host method and event from generated metadata, one row each
- lifecycle imports and exports, callbacks, and timers
- load, contract, import, and link gates
- WASI filesystem, clock, random, CLI, and socket surfaces
- process jobs, tasks, streams, and child slots
- UI objects, focus, editor registrations, variables, options, diagnostics,
  decorations, and statusline
- cross-cutting limits, isolation, cancellation, and cleanup

Columns are `Surface`, `Required grant and scope`, `Allowed evidence`,
`Denied and no-effect evidence`, `Limit, recovery, and cleanup evidence`,
`Status`, and `Notes`.

Status is `covered`, `gap`, or `accepted boundary`. A gap says what evidence
is missing and names its finding ID once logged. An accepted boundary names
the written decision and shows the test for the part the host can enforce.
Missing evidence is never `covered` and never `accepted boundary`.

## Implementation slices

Each slice is one branch from `main`, merged before the next. Audit slices are
docs only and add findings to the roadmap log when they find them. A gap that
needs a behavior fix or missing test becomes its own finding PR; keep unrelated
findings in separate PRs.

### R2.1 Build the matrix

Type: docs only.

- Add `docs/design/plugin-safety-matrix.md`.
- Derive method and event rows from generated metadata and policy. Add the
  lifecycle, WASI, stream, UI, registration, and cross-cutting rows.
- Fill in current evidence by test name and file. Check every
  `UNCOVERED_METHODS` and `UNCOVERED_EVENTS` reason against the named suite.
  Mark missing or vague evidence as `gap`.
- Keep the existing conformance coverage check as the contract completeness
  check. Do not add a second enforcement table.

Exit: every row has a status and concrete evidence or a gap. No blank cells and
no suite names standing in for tests.

### R2.2 Audit load and authorization

Type: audit and docs. Behavior fixes are separate finding PRs.

Audit:

- component path, hash binding, contract mismatch, undeclared and nested
  imports, multi-capability imports, and the linked interface set
- every method and event capability, command gate, path, command, host, task,
  and editor-command scope, revision check, UI ownership, focus queue, config
  and diagnostics ownership, and cross-plugin isolation
- event filtering, callback delivery, queued-event revocation, and mutation
  ordering before a host method changes editor state

Exit: every access-control row has allowed and denied/no-effect evidence, or a
logged gap. A denial that reaches editor state, queues work, or returns a
different error than the contract requires is a finding.

### R2.3 Audit limits and failure isolation

Type: audit and docs. Behavior fixes are separate finding PRs.

Audit:

- component, memory, table, stack, invocation, event, host response, diagnostic,
  process output and stdin, stream, queue, handle, timer, connection, child,
  and task caps
- epoch deadlines, host and socket wait budgets, post-deadline rejection, cap
  boundaries, straddling reads and writes, and recovery after a handled cap
- traps, backoff, the fifth strike, counter reset, fresh session recovery, and
  the accepted `process.spawn` descendant bound

Exit: every cap and failure path has boundary and recovery evidence, or a
written accepted boundary with a test for the enforceable part.

### R2.4 Audit editor-loop isolation, cancellation, and cleanup

Type: audit and docs. Behavior fixes are separate finding PRs.

Audit:

- no guest call on the editor loop, one worker and one executing guest task per
  plugin, and bounded command, event, UI, and operation queues
- blocked or slow host calls, blocked socket waits, interactive waits, and
  cancellation without stalling the editor
- stop, restart, disable, reload, update, and grant revocation during queued
  work, an in-flight host call, a write, or a stream wait
- cleanup of handles, focus entries, registrations, timers, jobs, tasks,
  streams, sockets, child slots, and pending futures without changing another
  plugin's state

Exit: no unexplained editor stall, leaked operation, repeated side effect, or
cross-plugin cleanup damage remains.

### R2.5 Close out R2

Type: docs and remaining test-only fixes.

- Close every matrix row as `covered` or `accepted boundary`.
- Close every finding in the roadmap findings log with its decision and status.
  Fix or accept every blocker and major finding, called high and medium in the
  roadmap exit criteria.
- Update `docs/design/plugin-wasm.md` or user docs only where the audit changes
  a claim or explains a limit that was not documented.
- Replace inaccurate `UNCOVERED_METHODS` and `UNCOVERED_EVENTS` reasons in the
  conformance coverage check.
- Run the required format, lint, and test commands, plus the conformance feature
  combinations that cover any changed network row.

Exit: no unexplained gaps, no open blocker or major finding, and the matrix and
code agree.

## Finding PRs

- Start from `main` and keep one finding per PR. Link the matrix row and
  finding ID.
- Add a regression test that fails before the fix. Reuse the conformance
  harness, app integration tests, unit tests, or fuzz target that owns the
  boundary.
- Fix the check at its existing enforcement point. Do not add a wrapper, a
  second policy table, or duplicate validation to make the test pass.
- If a fix needs a contract change, new API, trust-boundary change, or
  architecture change, stop and write a separate proposal before changing
  behavior.
- If a boundary is accepted instead of fixed, record the reason and the test
  for the enforceable part. A missing test is a gap, not an accepted boundary.

## References

- [Wasmtime threat model](https://github.com/bytecodealliance/wasmtime/blob/main/.oss-scanner/threat_model.md)
- [What Wasmtime considers a security vulnerability](https://docs.wasmtime.dev/security-what-is-considered-a-security-vulnerability.html)
- [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)
- [OWASP Authorization Testing Automation Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Testing_Automation_Cheat_Sheet.html)
- [OWASP WSTG: WebAssembly Host Boundary and WASI Misconfigurations](https://github.com/OWASP/wstg/blob/master/document/17-WebAssembly_Testing/05-WebAssembly_Host_Boundary_and_WASI_Misconfigurations.md)
- [OWASP WSTG: WebAssembly Resource Exhaustion and Concurrency](https://wstg.owasp.org/latest/17-WebAssembly_Testing/06-WebAssembly_Resource_Exhaustion_and_Concurrency)
