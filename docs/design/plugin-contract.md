# Plugin contract and runtime model

Status: Accepted, 2026-12-19. Implemented for `kawi:plugin@0.14.0` and
SDK 0.14.0 on 2026-12-20. This ADR supersedes the frozen-contract and
synchronous-poll assumptions in `docs/design/plugin-wasm.md` for the
Experimental revision. The runtime safety properties in that document remain in
force unless this ADR changes them.

## Context and Problem Statement

The plugin runtime is enabled by default while the plugin API remains
Experimental. The current contract is spread across WIT, JSON-RPC Rust types,
the WASM import policy table, capability definitions, maturity metadata, and
hand-written API signatures. Tests keep them in agreement; no single source
generates them.

The runtime is synchronous. Jobs and tasks expose `poll()`, and interactive UI
blocks the invocation. Wasmtime 50 supports component-model async, but Kawi does
not enable it. Wasmtime also has no host API to cancel a running concurrent
guest task without dropping its `Store`; cooperative guest cancellation can be
delayed or ignored.

UI state uses global singletons. Progress ownership stops at a global handle ID,
so another plugin that knows the ID can operate it. Prompts, pickers, overlays,
panels, and native settings can overlap or hide each other without one focus
owner. Installed plugins have a code directory, a lockfile entry, and settings,
but no private data root. Uninstall removes code and the lockfile entry only.
Kawi has no storage quota or secret store.

Changing these areas in separate contract revisions would make plugin authors
rebuild repeatedly. The shared model has to be settled first.

## Decision Drivers

- Plugin authors need one generated and documented contract, not several tables
  that can drift.
- Wasmtime cancellation limits are real constraints. Safety cannot depend on
  guest cooperation.
- Stable plugin data and UI ownership need explicit lifecycles, not incidental
  global fields.
- Limits are useful only when Kawi can enforce them. Others must be documented
  as bounds.
- Experimental revisions may break, but they should be deliberate, diagnosable,
  and batched.

## 1. Canonical contract

WIT remains canonical for the package version, worlds, interfaces, functions,
and type shapes. One metadata file beside the WIT package owns host policy that
WIT does not express: capability requirements and import rules, maturity and
deprecation, JSON-RPC method and event names, typed error mapping, and
interactive and mutation flags. Metadata entries are keyed by fully qualified
WIT identifiers and never inferred from interface or function names.

A build-time generator parses WIT and the metadata file with the WIT model and
fails on missing, extra, or mismatched entries. It produces:

- JSON-RPC request, response, and event types and their lowering from WIT types.
- Host call dispatch and bridge glue from WIT imports to editor requests.
- Capability names, requirements, import rules, and WASI import policy.
- Maturity, deprecation, replacement, interactive, and mutates metadata.
- API signatures, error definitions, version constants, and the
  `kawi plugin api` report.
- A machine-readable contract manifest for other SDKs and conformance fixtures.

The generated registry is the only runtime registry. Host dispatch, policy, and
capability tables are not copied by hand. Hand-written Rust mirrors are removed
as generation covers them. Generated files are not edited, and a snapshot
covers WIT and metadata so an unplanned contract change fails checks. Updating
the snapshot is part of a contract revision.

Custom WIT annotations are not a second metadata source. Arbitrary annotations
are not standardized yet, and the component-model feature gates describe
package versioning rather than Kawi capabilities or API maturity.

## 2. Async execution, streams, and cancellation

The runtime enables Wasmtime component-model async and concurrency support. Job
and task `poll()` calls are replaced by typed streams and waits by futures. This
removes the rule that guest components must store events until a later call.

Each plugin keeps one worker thread with one `Store` and one executing guest
task at a time. Async host I/O suspends the guest without holding a thread or
blocking the editor loop. It does not run parallel guest calls against one
instance. Request and event queues per plugin are bounded. The editor loop
submits work and handles host requests asynchronously, and callbacks are queued
rather than re-entering WebAssembly. Host operations that need editor state
cross the bridge as request IDs; their futures resume the worker after the
editor replies.

An operation that produces events returns a typed stream for the events and a
terminal future for its result. Events are ordered, and the terminal future
resolves once with exit, failure, or cancellation details. No event follows the
result. Dropping a subscription requests cancellation of its job or task. Event
buffers are bounded; when a consumer is slow, the producer stops draining child
output and applies backpressure instead of growing memory.

Graceful cancellation requests a cooperative stop and leaves the result pending
until the operation terminates. Kill forces termination and uses the same
terminal path. Plugin stop, restart, disable, revocation, and failure terminate
every owned operation and resolve every open terminal future.

The manifest timeout is a wall-clock budget for each executing guest slice.
Ordinary host requests stay within the remaining budget. Suspended waits on
interactive UI or long-running resource streams do not consume it. A resumed
slice receives the full budget. There is no cumulative CPU-time quota.

Deadline expiry must reject the result even when Wasmtime returns `Ok` after the
deadline. Kawi checks expiry at host boundaries before committing an
invocation. While guest code is executing, epoch interruption traps it. An
expired, trapped, or force-stopped guest loses its `Store` and all pending
guest tasks; the next invocation builds a fresh instance.

Wasmtime cannot cancel a running concurrent task through a host API without
dropping its `Store`. Kawi therefore never waits for guest cooperation to stop
or revoke a plugin. Cooperative cancellation applies to host-owned operations,
queued work, and unstarted guest work. A guest that ignores cancellation is
stopped by trapping or dropping its store.

## 3. Concurrent UI handles

Every plugin-created UI object has an opaque handle carrying an owner, kind, and
non-reused generation. Operations validate the owner against the calling plugin
before touching state. Capabilities authorize opening a kind; they do not
authorize operating another plugin's handle. A closed, stale, or foreign handle
returns a typed not-found or closed error without revealing the other handle's
metadata.

UI state is held per handle instead of in global prompt, progress, overlay,
panel, or settings slots. Panels, progress items, and overlays from different
plugins can coexist within bounded limits. Statusline output and messages remain
per-plugin state. Exceeding a handle or queue limit returns an explicit limit
error; opening an object never replaces another plugin's object.

One foreground focus stack contains native Kawi dialogs and interactive plugin
requests: prompts, pickers, and overlay key waits. Only the top entry receives
keyboard and paste input. Native dialogs stay above plugin requests, and a
request waits in a bounded queue until it reaches the top. Multiple overlays are
ordered on the stack, and only the focused overlay receives key events. Panels
and progress never take focus and never hide an active prompt or picker.

Only real input answers or dismisses a foreground request. Plugin messages,
synthetic keys, and callbacks cannot submit or cancel another surface. Escape or
closing a focused request completes it once with cancellation and advances the
stack; focus then returns to the previous owner. Pending futures resolve with
cancellation.

Stopping, restarting, or disabling a plugin closes or fails all its handles and
removes its queued requests as part of its resource cleanup. Another plugin's
handles and focus wait remain unchanged.

## 4. Plugin storage

Plugin-owned persistent files live under a dedicated data root, separate from
the installed code directory:

- Managed plugin: `$XDG_DATA_HOME/kawi/plugin-data/<name>`
- Development plugin: `$XDG_DATA_HOME/kawi/plugin-data-dev/<name>`

The roots use the same XDG data fallback as other Kawi state. The validated
plugin name selects one child directory, which is created with user-only
permissions when first used and can never resolve outside the Kawi-owned data
root. The installed code directory and update staging area are never plugin
data storage.

Manifest path scopes accept `$PLUGIN_DATA` wherever they accept `$PLUGIN_DIR`.
The data root is not preopened or granted implicitly. A plugin gets WASI or
child-process access only by declaring `fs.read` or `fs.write` for a path under
`$PLUGIN_DATA`, with the same preopen, canonicalization, and sandbox rules as
other paths. No new capability name is added.

Disable, enable, restart, reload, and update preserve plugin data. Update
replaces code only. A failed update before the new version runs leaves code and
data unchanged. Once a new version has run, rolling back code does not roll back
data. The plugin owns its schema, migrations, backups, and compatibility with
older data. Kawi does not rewrite plugin data during contract revisions.

Uninstall first stops the plugin. Its confirmation names the installed code,
lockfile entry, plugin settings, and private data to remove. Code and data are
staged inside Kawi-owned directories before the lockfile and settings are
changed, so a failed configuration write can restore them. After commit, the
staged trees are deleted; a deletion failure reports the remaining Kawi-owned
path. Kawi never deletes a path reached through an ordinary plugin path grant
or outside its private data root. Development plugins are user-managed, so
plugin commands do not delete their code or data.

Kawi enforces no per-plugin storage quota. Host filesystem capacity and any
external filesystem quota are the documented bound. A cap on only the private
root would not bound a plugin that also has `fs.write` or `process.spawn`, and
scanning or advisory checks would not make it an enforced limit. A future hard
quota requires routing storage through a host API and denying arbitrary
filesystem and process access, which is a separate design.

There is no host secret-storage API in this revision. Settings, lockfiles, logs,
and plugin data are plain files readable by the user's processes, not a
credential vault. Help documentation must say not to store secrets there. A
keyring-backed API requires a separate threat model and platform
implementation.

## 5. Resource limits and documented bounds

| Area | Policy |
| --- | --- |
| Guest memory, tables, stack, component size | Keep the existing 64 MiB memory, 1,048,576 table-element, 512 KiB stack, and 64 MiB component limits as enforced requirements. |
| Guest CPU and deadlines | Use epoch interruption for wall-clock execution slices, not fuel. Fix expiry so an invocation cannot succeed after its deadline. |
| Direct child processes | Enforce one pool of 16 concurrent direct child slots per plugin, shared by `process.run`, jobs, and tasks, with the existing four-task sublimit. Refuse a spawn before creation when the pool is full. |
| Descendant processes | A spawned trusted program may fork or daemonize. Descendants are a documented bound unless the platform sandbox adds a process-tree limit; process-group cleanup is not a guarantee. |
| Storage | No Kawi quota. Host filesystem capacity and external filesystem quotas are the bound. |
| Streams and UI | All event queues, handle tables, and focus queues are bounded. Producers apply backpressure or return a limit error. |
| Network, output, and queues | Keep the existing connection count, per-connection and session byte budgets, process output, stdin, event queue, timer, diagnostic, and panel bounds. |

Fuel is rejected because it adds instrumentation cost, changes timeout from wall
clock to instruction count, and is not needed for deterministic execution.
Epoch interruption is approximate: overshoot can include the epoch interval and
one bulk-memory operation, bounded here by the 64 MiB guest memory limit. The
guarantee is bounded single-slice execution, not precise CPU accounting.

A direct child-process slot is enforceable by the host before spawn on every
platform. A whole process tree is not: Landlock limits filesystem and execution
rights, not process creation, and macOS has no equivalent boundary. Making
process-tree quotas a requirement needs platform-specific containment work and
a separate policy for plugins that intentionally start long-running servers.

## 6. One revision and compatibility

All contract-shape changes in this Phase 2 batch ship in one coordinated
Experimental revision, `kawi:plugin@0.14.0` with SDK 0.14.0. Storage, typed
errors, command arguments, UI messages, async streams, and UI handles do not get
separate contract bumps. Work that does not change plugin-visible APIs,
including generator parity, internal state changes, and deadline or process-slot
enforcement, can land before it.

Implementation order:

1. Add the canonical generator and snapshot, generate the current contract, and
   prove parity with existing hand-written tables before removing them.
2. Enforce existing limits correctly and move internal UI ownership and resource
   tracking to per-plugin state where behavior does not require a new contract.
3. Cut one Experimental WIT package and matching SDK release containing the
   contract changes. Update fixtures, example plugins, scaffold, docs, and
   conformance coverage in the same change.

Phase 2 implementation status, last updated 2026-12-20:

- Step 1: done in `750317fd`.
- Step 2: done.
  - Done: one wall-clock deadline per executing guest slice, with expiry,
    traps, stop, restart, disable, revocation, and failure dropping the
    `Store` and pending work (`3536074d`).
  - Done: one 16-slot direct-child pool per plugin shared by `process.run`,
    jobs, and tasks, with pre-spawn refusal and the four-task sublimit
    (`67a82222`).
  - Done: progress operations validate the calling plugin, progress state is
    held per plugin, and stopping a plugin removes only its progress and queued
    overlay events (`68e2b435`).
  - Done: prompts, progress items, overlays, and panels use per-handle state
    with an owner, kind, and non-reused ID under 64 handles per plugin, so UI
    objects from different plugins coexist without replacing one another.
  - Done: one bounded foreground focus queue holds prompts, pickers, and
    focused overlay waits with top-only keys and paste, native dialog
    precedence, synthetic-input guards, single completion, focus restoration,
    and per-plugin cleanup that preserves other plugins.
  - Done: progress ownership errors return `PROGRESS_NOT_FOUND` (`-32041`), and
    handle or focus-queue saturation returns `UI_LIMIT` (`-32042`).
- Step 3: done. `plugin.wit`, metadata, generated code, and SDK are
  `kawi:plugin@0.14.0` and `0.14.0`; async lifecycle, streams and futures,
  interactive UI awaits, plugin storage, and conformance coverage are in the
  implementation.

Rebuild is required for an Experimental revision. Kawi links exactly one WIT
package version and does not run old and new contract hosts side by side. Even
additive WIT changes keep an exact package namespace, so the next revision
still uses a new package version. A component built for an older package fails
before instantiation with a diagnostic naming its package version and the host
version. Kawi never invokes a mismatched component to discover what it needs.
An installed managed plugin stays installed but unloaded with a warning until an
updated release is installed; its enabled preference, lockfile entry, settings,
and private data are preserved. Deprecation metadata guides authors within a
release but does not promise cross-version support.

The existing release freeze remains a guard against accidental drift. A
deliberate revision updates WIT, metadata, snapshot, generated code, SDK
version, fixtures, and documentation as one reviewed change. Stability
semantics and compatibility windows after 1.0 are outside this ADR.

## Consequences

- Good: one generated contract removes policy and signature drift.
- Good: async streams remove polling while one serialized guest task keeps state
  deterministic.
- Good: UI ownership and plugin data have clear lifecycles that survive one
  plugin stopping or changing.
- Good: component cancellation does not trust a guest that ignores it.
- Bad: async runtime setup, stream terminal semantics, focus queues, and storage
  cleanup need conformance coverage before release.
- Bad: authors must rebuild for the coordinated revision and cannot keep using
  an old package during a transition.
- Bad: storage capacity, cumulative CPU use, and descendant process trees remain
  host bounds rather than Kawi-enforced quotas.

## Confirmation

Conformance coverage must include generated-contract drift, stale package
rejection before instantiation, deadline expiry returning failure rather than
success, stream backpressure and terminal-once behavior, cancellation with an
uncooperative guest, cross-plugin handle rejection, focus queue and
native-dialog precedence, private-data preservation on update, removal only
inside owned roots, and direct-process slot exhaustion. Existing WASM limit,
trap recovery, revocation, network, and sandbox tests remain.

## References

- Component model [WIT](https://component-model.bytecodealliance.org/design/wit.html)
  and [async](https://component-model.bytecodealliance.org/design/async.html).
- Wasmtime concurrent calls and cancellation limitation:
  https://docs.wasmtime.dev/api/wasmtime/component/struct.Func.html and
  https://github.com/bytecodealliance/wasmtime/issues/11833
- Wasmtime interruption and epochs versus fuel:
  https://docs.wasmtime.dev/examples-interrupting-wasm.html
- Wasmtime configuration and deterministic execution:
  https://docs.wasmtime.dev/api/wasmtime/struct.Config.html and
  https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html
- WASI filesystem types (quota error only):
  https://github.com/WebAssembly/wasi-filesystem/blob/main/wit/types.wit
- XDG Base Directory:
  https://specifications.freedesktop.org/basedir/latest/
