# WebAssembly plugin runtime

Status: experimental escape hatch. `docs/design/plugin-contract.md` supersedes the frozen-contract, synchronous-poll, UI singleton, and storage assumptions in this document for the `kawi:plugin@0.14.0` and SDK 0.14.0 revision. The runtime safety properties below remain in force unless that ADR changes them. The install-time trust model in `docs/help/plugins.md` supersedes the grant flow described in older sections. Managed plugins declare host APIs and are trusted at install time; the WASM sandbox still enforces the linked interface set. The `wasm` feature is enabled by default; `--no-default-features` builds Kawi without the runtime. The runtime validates hashes, inspects imports, instantiates components, calls async lifecycle functions, bridges granted host interfaces, forwards events, scopes WASI preopens, enforces epoch and memory limits, runs authorized processes, delivers asynchronous job and task streams, enforces outbound TCP policy, and caps inbound and outbound bytes per connection and per session. The shared conformance harness covers core semantics, grant parity, stale revisions, queued revocation including mid-write revocation, trap and recovery, oversize invocation, event, host response, diagnostics, and component payloads, input hygiene, advertised versus linked interface parity, WASM limits and load-time failures, and every host method and event that has a conformance fixture. Editor command composition, runtime command registration, runtime keymaps, plugin settings, timers, variables, option writes, overlays, pickers, and project tasks are covered by app integration tests because they depend on editor state and the event loop. Guest network rows cover explicit IP success, denied destinations, DNS lookup denial and allowlisting, UDP, bind, accept, mapped, link-local, loopback, restart socket closure, connection caps, connection reuse, inbound and outbound byte caps, session byte totals, rebinding, mixed answers, and all-private answers. Hostname-positive connect and scripted resolver rows run under the debug-only `wasm-test-network` feature; the default build still denies loopback hostnames and uses the real resolver. A build with `--no-default-features` does not compile or execute WebAssembly plugins. The separate `fuzz` workspace exercises host imports, network policy, byte wrappers, process framing, authorization, and mock process execution.

## Principles

- Object capabilities: a plugin can use only the interfaces linked into its instance. An ungranted interface does not exist for the plugin.
- Deny by default: no preopens, no network, no process execution, and no host interfaces unless granted.
- Complete mediation: every host call crosses the same capability registry and editor request path used by built-in features.
- One contract: host methods, events, capability names, and WIT interfaces are defined once and checked for parity in tests.
- Least privilege: linking is fixed at instantiation. Revocation restarts the instance.

## Runtime

Use Wasmtime 50 with the component model and WASI Preview 2, pinned exactly in the workspace manifest behind the `wasm` Cargo feature. See [Wasmtime maintenance](#wasmtime-maintenance) for update and audit policy.

Each plugin owns one `Store` and one worker thread, with one executing guest task at a time. The editor loop never calls into WebAssembly. Host imports send a request to the editor loop over a bounded channel and suspend the guest task until the editor responds; queued callbacks and async operations wake the worker without re-entering WebAssembly. Suspended interactive waits do not consume the invocation budget. A restart or shutdown terminates pending operations and resolves their futures before it is queued, so a blocked worker cannot delay revocation. Revocation drops queued events, autocmd callbacks, and timer callbacks before execution. Restart and shutdown drop queued non-lifecycle work and fail queued invocations with the cancellation error; reload clears plugin timers synchronously before replacing or restarting the host. An event already delivered to the guest may finish, including a host call already in flight; the conformance suite treats that in-flight write as committed and asserts it is not repeated.

Component compilation is host work and is not charged to `timeout_ms`. Compiled components are cached in memory by their verified SHA-256 hash, and the disk cache stores serialized components under the same key. Each entry carries a SHA-256 checksum over the key and serialized bytes; a corrupt or mismatched entry is removed and the source component is compiled again. The in-memory cache is bounded. Instantiation and `init` are charged to the per-call budget; a timeout there is a start failure.

Limits:

- Epoch interruption with a per-call deadline.
- A wall-clock budget from the manifest `timeout_ms` per call, checked through the epoch callback and applied to host request and socket readiness waits.
- A 64 MiB memory limit, a 1,048,576 element table limit, and a 512 KiB stack limit.
- A 64 MiB component size limit.
- An 8 MiB inbound cap and an 8 MiB outbound cap per TCP connection.
- A shared 64 MiB byte total per session across inbound and outbound streams. The session total is the binding limit for wide fan-out: 64 connections times 16 MiB per connection is 1 GiB of per-connection headroom, so a plugin hits the session total before it can use every per-connection cap. Budget work per invocation, not per connection.
- Bounded host message sizes, UI throttles, and diagnostic publish limits.
- One instance and one linear memory per plugin.

A trap counts as a crash and uses the existing backoff and five-strike disable path. The failed session is discarded and rebuilt on the next allowed attempt.

Epoch accounting excludes time spent blocked in host calls because the guest is not executing. Each call receives a fresh deadline. A trap marks the plugin as errored and a later invocation or restart builds a fresh instance.

## Wasmtime maintenance

Wasmtime publishes a major release on the 20th of each month. A normal release is supported for two months; every twelfth release is an LTS release supported for 24 months. Review the current supported release and its security advisories before each Kawi release and at least monthly. Updates are explicit commits that move the exact Wasmtime and Wasmtime WASI pins together, record the reviewed release, and pass the conformance suite, the feature-graph check, `cargo deny`, and `cargo vet`. Do not pin a release candidate.

Security advisories affecting Wasmtime or its dependency tree block release. Upgrade to a fixed Wasmtime release when available. If no fixed release exists and the affected code is reachable, backport the fix to the pinned release or document the exposure and mitigation before shipping. `cargo deny` checks advisories, licences, duplicate versions, and allowed sources in CI. Any advisory ignored in `deny.toml` needs a reachability assessment, a reason, and an expiry.

`cargo vet` runs in CI. The exemptions in `supply-chain/config.toml` are a startup baseline for the existing dependency tree, not an allowlist. Retire them incrementally, starting with Wasmtime and its direct dependencies. Use `cargo vet suggest` to pick the smallest audits and `cargo vet diff` to review version changes, sharing audits through trusted imports where available. New dependencies and Wasmtime updates need a reviewed audit or a temporary exemption with a stated reason, not an automatic extension of the blanket list.

## Contract

The WIT package is `kawi:plugin@0.14.0` in `crates/kawi-plugin-sdk/wit/plugin.wit`. The SDK owns the contract and the runtime consumes the same file. Components built against an earlier package must be rebuilt because the import namespace includes the version.

Interfaces:

- `editor-read` requires `editor.read`.
- `editor-write` requires `editor.write`.
- `editor-buffers` requires `editor.buffers` and lists and reads buffers.
- `editor-buffers-write` requires `editor.buffers.write` and is scoped to its declared paths for opening files and editing the active buffer. It also creates and closes plugin-owned scratch buffers.
- `editor-windows` requires `editor.windows` and lists, inspects, focuses, opens, and closes windows.
- `editor-control` requires `editor.control` and sets the active buffer cursor, selection, and mode.
- `options-read` requires `options.read` and lists and reads editor options.
- `options-write` requires `options.write` and sets and resets editor options.
- `editor-schedule` requires `editor.schedule` and manages one-shot and repeating timers.
- `editor-variables` requires `editor.variables` and manages global, plugin, buffer, and window variables.
- `editor-execute` requires `editor.execute`.
- `editor-decorations` requires `editor.decorations` and publishes highlights and virtual text.
- `editor-signs` requires `editor.decorations` and publishes gutter signs.
- `config-read` has no capability requirement because it only exposes the plugin's own settings.
- `ui-message` requires `ui.message`.
- `ui-prompt` requires `ui.prompt`.
- `ui-progress` requires `ui.progress`.
- `ui-statusline` requires `ui.statusline` and publishes status line segments.
- `ui-panel` requires `ui.panel` and controls a read-only docked text panel.
- `ui-overlay` requires `ui.overlay` and controls one floating styled text overlay with key and paste events.
- `ui-picker` requires `ui.picker` and opens the native selection list.
- `callback-handler` delivers autocmd and timer callbacks to the component.
- `diagnostics-publish` requires `diagnostics.publish`.
- `process-run` requires `process.spawn`.
- `process-jobs` requires `process.spawn`, exposes the asynchronous job lifecycle, and returns bounded event streams and a terminal future.
- `task-runner` requires `task.run`, lists configured tasks in scope, starts and cancels tasks, and returns bounded event streams and a terminal future.
- `editor-autocmds` requires `editor.autocmds` and registers, removes, lists, and clears asynchronous autocmds.
- `lifecycle` is exported by the plugin and contains async `init`, `invoke-command`, and `on-event`.
- `callback-handler` is exported by components and receives matched autocmd callbacks and timer firings. The callback payload is typed for the new window, language, and user events. These events are delivered to autocmds, not to `on-event` subscribers.

Interactive prompt, overlay wait, and picker calls suspend the invocation deadline until the host responds. Progress calls remain bounded by the invocation deadline.

Positions use line and UTF-8 byte column. Revision checks, origin handling, and error codes match the JSON-RPC protocol.

`fs.read`, `fs.write`, and network access use WASI instead of custom interfaces. WASI preopens are derived only from grants and must be directories; a file grant is skipped with a warning. Manifest path scopes accept `$PLUGIN_DATA`, which resolves to the plugin's private data root but is not preopened or granted implicitly. The network is denied by default.

## Network

`net.connect` grants enable outbound WASI TCP connect only. UDP, listen, accept, and bind stay disabled except for the wildcard ephemeral bind that connect needs. Hostname grants are resolved once when the session is built with a five-second cap, and only globally routable answers are pinned. Mixed answers pin only the public addresses. The session never re-resolves a hostname, so TTL expiry cannot widen the pinned set; a long-lived session keeps the addresses pinned at build time. Explicit IP grants allow that exact address and port, including loopback and private addresses. The socket address check permits TCP connect only to a pinned address and permits the wildcard ephemeral bind that connect needs. A hostname that resolves to a private, loopback, link-local, shared, documentation, benchmarking, multicast, reserved, 6to4, Teredo, or IPv4-mapped non-public address is denied.

WASI name lookup is replaced with a filtered resolver. The guest can resolve only hostnames present in the grant, and the resolver returns only the public addresses pinned for that hostname. IP literals are returned without an external request when name lookup is enabled. Resolution failure fails closed with no pinned addresses. A failed or timed-out resolution emits a `network warning` that appears in `:plugin list` and `:plugin logs`; the plugin still starts, and the warning does not count toward the five-failure disable. Arbitrary names are denied before any DNS request. The conformance suite exercises denied lookup, non-granted lookup, IP literal lookup, hostname-positive connect, rebinding, mixed answers, and all-private answers through the guest. The debug-only test resolver is scripted per session and counts calls, so the suite asserts one resolution per live session, no pin-set widening from later answers, and re-resolution after restart. An all-private answer produces a clean name lookup error rather than an empty address list, and never a trap.

Each session allows at most 64 simultaneous TCP connections. A connection releases its slot when the guest drops the socket or shuts down both directions, so connect-and-disconnect loops do not exhaust the cap. The cap is per plugin session, not global. Denied attempts do not consume a slot. Each connection also has an 8 MiB inbound cap and an 8 MiB outbound cap. Reads are limited to the remaining budget, so a read that crosses the cap returns a short read; the next read returns EOF. Writes are limited by the permit, so a write that crosses the cap is shortened to the remaining budget; the next write fails as closed, and the socket stays open for reads. Socket readiness waits use the invocation budget in both directions, so a peer that stops reading or sending cannot hold the call past that budget. A handled cap hit is a normal stream error and does not count as a crash; an unhandled one follows the normal invocation failure path. The conformance suite checks the plugin is still ready immediately after each cap and then makes a successful call. Reconnecting starts fresh per-connection budgets. All streams in a session share a 64 MiB byte total across inbound and outbound. When the session total is exhausted, reads return EOF and writes fail as closed. A restart, or a grant change that restarts the plugin, builds a new session, resets the budgets, and re-resolves hostnames. A live session never re-resolves, so a service that changes IP address keeps the old pinned address until restart. Resolution happens while the session is built, not inside an invocation, so the five-second cap is a bounded startup cost rather than part of the invocation budget. A timeout fails closed and leaves the worker restartable.

Known limits: the caps apply to WASI TCP streams, not plugin-spawned process or job traffic. The session total is shared across both directions, so a plugin that reads a large amount has less room to write. The caps count bytes at the WASI stream boundary, not kernel buffers.

Settings are declared in the manifest with typed defaults, choices, and numeric ranges. User overrides live in `$XDG_CONFIG_HOME/kawi/plugins.toml` under the plugin name. Invalid values fall back to defaults and are logged. Kawi reads the file on demand so changes apply without restarting the plugin.

A component that imports a Kawi interface not requested by its manifest is rejected before instantiation. An import that exposes multiple capabilities requires the manifest to request all of them, while a grant of any one capability is enough to instantiate. A requested but ungranted import fails startup with the missing capability, emits a capability request to the editor, and restarts after a persistent grant. Startup prompts offer persistent grants only because linking is fixed at instantiation. Requests are deduplicated by plugin, capability, and request hash for the session, so restarts and permission reloads do not repeat a denied prompt. Multiple granted imports restart the instance once after the prompt queue drains. Linking supplies only granted interfaces. The manifest request hash includes the component hash, so replacing the binary reopens consent.

## Manifest

```toml
name = "example"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "plugin.wasm"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[capabilities]
"editor.read" = true
```

`runtime` defaults to `wasm` and `wasm` is the only accepted value. The component path must stay inside the plugin directory. The declared hash must match the file at load time.

## Inspection

`:plugin inspect <name>` prints the runtime, component, computed hash, declared hash, request hash, requested capabilities, declared settings, and, when the `wasm` feature is enabled, the component imports. The computed hash comes from the bytes that were hashed at load and is checked again before the component is compiled for inspection.

Import inspection runs before instantiation. It rejects imports that exceed manifest requests and reports the imports that a user is being asked to grant.

## Testing

Implemented:

- Lifecycle invocation, editor state bridging, event forwarding, denied imports, wall-clock exhaustion, blocked host-call cancellation, restart cancellation, and discarded stores after traps.
- Preopen traversal, absolute-path, symlink escape, and read-only write attempts.
- Component inspection, hash binding, malformed input, renamed imports, nested imports, versioned WASI imports, and precompiled cache integrity.
- Process command scope enforcement, resolution at call time, shell-free argument passing, output and runtime caps, and the capability error code.
- Shared conformance table for the WASM runtime: echo, denial, revocation, stale revision, grant combinations, queued revocation, mid-write revocation, trap and recovery, timeouts, invocation, event, host response, diagnostics, and component payload size, advertised versus linked interface parity, input hygiene, WASM limits, WASM load-time failures, and every host method and event that has a conformance fixture or an explicit app-level coverage note.
- App-level WASM tests for settings defaults, overrides, live reload, validation fallback, and editor command composition.
- Fixture sources under `tests/fixtures/wasm/src` rebuilt in CI with `wasm-tools`.
- Guest network fixtures under `tests/fixtures/wasm/network`, rebuilt in CI with the `wasm32-wasip2` target and `wasm-component-ld`.
- Settings and composition fixture under `tests/fixtures/wasm/config`, rebuilt in CI with the SDK and `wasm32-wasip2` target.
- Network policy tests for DNS pinning, rebinding, mixed answers, resolver failure, resolver timeout, connection caps, filtered name lookup, mapped addresses, and address classification.
- Guest restart-closure, connection-cap, connection-reuse, and byte cap rows run in the default WASM build. The cap rows cover exact inbound and outbound limits, straddling short reads and writes, a vectored write path, a splice path, a peer that stops reading, a peer that stops sending, mixed-direction session accounting, repeated close and reconnect, and the shared session total. Hostname-positive, rebinding, mixed-answer, and all-private rows use the debug-only `wasm-test-network` feature. Without that feature the scripted rows are reported as not-supported under `TestResolverRequired` instead of running without a resolver.
- Release builds for the default and `--no-default-features` feature sets, plus a feature-graph check that fails if `wasm-test-network` is enabled.
- Fuzz targets for network address parsing, pinned-set policy, byte-counting wrappers, JSON-RPC framing, host-method authorization, editor and diagnostics semantics, sanitization, error normalization, and mock process authorization.

## Fuzzing

The `fuzz` workspace is excluded from the main workspace and runs on nightly with `cargo-fuzz` and `libfuzzer-sys`. Targets call host-side functions directly and use fake streams, a fake resolver, and a mock process executor. They assert capability denials produce no editor effect, edits preserve UTF-8 and revisions, diagnostics respect the 1000/4096/256 caps, sanitized text has no control characters, errors use the conformance normalization set, and ungranted commands are denied without spawning.

Fuzzing is complete. Run targets with `fuzz/run.sh smoke` for the 30 second PR check or `fuzz/run.sh nightly <target>` for the scheduled budget. The runner sets `-max_len`, `-rss_limit_mb`, and `-malloc_limit_mb` per mode. Pull requests that touch the host boundary run the smoke job. The weekly schedule and manual dispatch run the six targets in a parallel matrix at 120 seconds per target, cache the corpus, and upload crash artifacts. See `fuzz/README.md` for the deliberate `libfuzzer-sys` vet exclusion and the line and region coverage model.

## Rollout

1. Contract, manifest fields, hash binding, component inspection, and engine foundation. Complete.
2. Lifecycle execution behind the feature flag with WASI scoping and host interfaces. Complete.
3. Network enforcement. Complete.
4. Shared conformance suite and fuzzing in CI. Complete.
5. Process runtime removal and contract freeze. Complete at the time. The process runtime is gone and the runtime is built by default with `--no-default-features` as the opt-out; the frozen `0.13.0` contract was superseded by the coordinated `0.14.0` revision in `docs/design/plugin-contract.md`.

Plugins remain an experimental escape hatch. Revisit the feature at 1.0; current contract revisions follow `docs/design/plugin-contract.md`.
