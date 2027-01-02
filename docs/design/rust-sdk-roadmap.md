# Rust plugin SDK roadmap

Status: Accepted, 2026-12-21. Phase 4 of `docs/design/plugin-v2.md` is
postponed while this plan runs.

Amended 2026-12-27: the plugin forcing wave in
`docs/design/plugin-forcing-wave.md` runs first and sets the order below.

Amended 2026-12-31: WASM remains the only plugin runtime; the Lua scripting
tier is dropped.

Amended 2027-01-01: R8 includes Neovim-style plugin port probes and performance
evidence, described in `docs/design/plugin-port-probes.md`.

Amended 2027-01-02: R6 expands `fuzzy-finder` into live grep, preview, and
replace, and starts plugin-driven UI primitive work. More Neovim-style port
probes drive later general primitives as they block. See
`docs/design/plugin-search.md`.

1. Fuzzy finder, building the harness along with it.
2. Surround.
3. Git gutter.
4. Go/no-go once the forcing-wave gates pass.
5. Finish R3: template test, error message pass, and authoring docs.
6. Formatter, fuzzy finder live grep and replace, task panel, and
   representative Neovim-style plugin port probes, as needed.
7. Have someone else write a plugin from the docs alone.
8. Release API 1.0.

Steps 5 onward assume a go. If it is a no-go, fix what failed first.

## Context and Problem Statement

The plugin runtime ships by default while the plugin contract is Experimental
at `kawi:plugin@0.14.0`. Rust is the only SDK with a template, example, and
tested authoring path. The next Phase 4 items were stabilization prerequisites,
starting with a non-Rust SDK and shared conformance kit. That order puts
breadth ahead of making the Rust path solid.

The Rust path is usable, but it has not been tested against enough real plugin
workflows. Compatibility rules are implicit, the safety test matrix is spread
across several suites, and plugin authors still need to run the editor to test
most behavior. Building a non-Rust SDK now would lock in those rough edges in a
second language.

This plan postpones Phase 4 and hardens the Rust path first. It starts with
compatibility, safety, and developer experience. Real stress plugins and port
probes then drive API width: they find awkward APIs and provide evidence for
any new host API.

## Goals

- State what breaks between contract revisions and prove old components load
  or fail closed with a clear message.
- Verify that the host, not the SDK, enforces capabilities, limits, and
  timeouts, and close any gaps with regression tests.
- Let a Rust plugin author build, test, inspect, and run a plugin without
  starting the editor for every change.
- Exercise real plugin workflows and record where the SDK, contract, or host
  API is awkward.
- Add host APIs only when a named plugin and scenario need them.
- Keep every change in small, reviewable PRs with tests and docs.

## Non-goals

- No stable plugin API or 1.0 contract promise.
- No non-Rust SDK, shared cross-language conformance kit, external maintainer
  dogfooding program, formal security review, or size/startup CI budget while
  Phase 4 stays postponed.
- No new host APIs before a stress plugin needs one.
- No change to the install-time trust model, Wasm sandbox, or accepted
  `process.spawn` platform limits.
- Stress plugins are development probes, not products that Kawi promises to
  maintain or ship.

## Principles

- Compatibility comes first. A clear version failure is better than an
  accidental partial load.
- The host enforces security. SDK helpers improve ergonomics and never replace
  host checks.
- Reuse existing tools before adding new ones: the conformance suite, fixture
  styles, WIT metadata generator, plugin CLI, and `examples/wasm-trim`.
- A behavior change includes its tests and docs in the same PR.
- A contract or safety defect found by a stress plugin is fixed immediately,
  regardless of the current roadmap milestone.
- Add an API only with a real workflow, an explicit capability and scope, and
  conformance coverage. "It might be useful later" is not a reason.
- Do not grow a long-lived branch. Each slice is one branch from `main`, merged
  before the next slice starts. Split a slice if its diff grows beyond its
  single purpose.

## Workstreams

### 1. Compatibility

WIT is versioned. During Experimental, each contract revision bumps the WIT
minor, the breaking boundary under 0.x semver, so components built for the old
contract fail to load. SDK crate releases must not do that: SDK and WIT
versions release independently. Policy and slices:
`docs/design/plugin-versioning.md`.

Work:

- Publish the Experimental compatibility policy: what is breaking, contract
  and SDK version rules, and how the manifest `protocol` field and WIT package
  version interact during install and load.
- Decouple SDK and WIT versions in tests, release checklist, authoring docs,
  and scaffold metadata. Expose the SDK target WIT version and test it. Add a
  CI guard against the last release and the change base: contract edits need a
  version bump in the same change and, since the last release, the next WIT
  minor plus an SDK minor bump. Release host support before a new contract SDK.
- Add pinned fixtures built against an older WIT revision and the current
  revision. Test that the current fixture loads and the old one fails closed
  with a message naming the required and found versions and the rebuild step.
  Include a malformed or missing-version case if the runtime can reach it
  without inventing a new format.
- Add a contract-change checklist to the release and freeze workflow: classify
  the change, update WIT, metadata, frozen snapshot, host outputs, fixtures,
  docs, and the SDK target; bump the SDK minor version for a new contract.

Done when the policy is published, SDK and WIT versions can release
independently, old and current fixtures prove the promised behavior with
readable errors, and contract PRs have one checklist to follow.

Full compatibility and deprecation policy with conformance tests remain P4.5.
This pulls forward version compatibility because the Rust path needs it now.

### 2. Safety

The runtime already rejects undeclared imports, checks capabilities, runs
plugins off the editor loop, enforces invocation timeouts, and covers memory,
table, stack, payload, network, and trap recovery limits in the conformance
suite. This workstream audits those guarantees for gaps and fixes what it
finds. It is not a rewrite. Plan and slices:
`docs/design/plugin-safety.md`.

Work:

- Build a coverage matrix: every host method and event, its capability, the
  denied-call test, and the relevant scope or limit tests. Mark unknowns as
  gaps instead of assuming coverage.
- Audit capability checks at load time and call time, including path, command,
  host, task, and editor-command scopes. Check that a denial has no editor
  effect and returns a documented error.
- Audit limits and failure isolation: infinite loops, out-of-memory, table and
  stack limits, oversized requests, responses, events, and diagnostics, traps
  and recovery, restart backoff, revocation during work, and plugin stop or
  disable cleanup.
- Check that a blocked or slow host operation cannot stall the editor loop and
  that cancellation and cleanup do not leak jobs, tasks, streams, or futures.
- Fix each gap in its own PR with a regression test. Reuse the conformance
  harness and fuzz targets before adding new test machinery.

Done when the matrix has no unexplained gaps, every high or medium finding is
fixed or documented with an accepted boundary, and stress plugins cannot freeze
or crash the editor through normal or broken behavior.

The accepted `process.spawn` trust boundary and `task.run` placement stay as
documented. The formal security review and threat model belong to P4.3 and stay
postponed; findings from this audit should feed it later.

R2 closed on 2026-12-26: the safety matrix has no gaps, and every R2 finding is
fixed.

### 3. Developer experience

Several pieces already exist: `kawi plugin new`, `build`, `inspect`, and `api`,
a generated template, `examples/wasm-trim`, the development plugin directory,
and the authoring guide. The main missing piece is testing a plugin without
launching Kawi. Plan and slices for the harness:
`docs/design/plugin-test-harness.md`.

Work:

- Add a headless plugin test harness. It should load a plugin manifest and
  component against a test host, invoke commands, deliver events and callbacks,
  capture host requests, return scripted host responses, and assert results,
  capability denials, and errors. It should not simulate the whole editor.
- Add one way to run those tests from a plugin project, either a small helper
  crate used from `cargo test` or a `kawi plugin test` command. Pick the smaller
  shape for the common cases; do not build both.
- Update the generated template to include one test that uses the harness.
  Keep the template small and add richer patterns to examples instead.
- Audit user-facing failures and make them actionable: WIT version mismatch,
  undeclared import, manifest path and field errors, hash mismatch, invalid
  component, denied capability call, timeout, and trap. Say what failed and
  what to change.
- Update the authoring guide around the real workflow: scaffold, edit, test,
  build, inspect, run as a development plugin. Add examples for workflows that
  the stress plugins prove, not for every host API.

Done when a new plugin from the template can build, pass a headless test,
inspect, and run without starting a full editor session, and the common
failures explain themselves.

### 4. Stress plugins

These are real, useful plugins with narrow scope. They are not benchmarks or
throwaway demos. Each one exercises a different combination of host APIs and
records friction for the workstreams above.

Keep each plugin in its own small crate under `examples/plugins/` and out of the
main workspace default build so `cargo test --workspace` stays fast. Add a CI
job that builds and tests them against the local SDK. If one becomes useful
outside development, give it a separate repository and release path.

Build them in this order:

1. **Formatter.** Format the current buffer with an external formatter from a
   command and, optionally, a save event. Stream process output, compute a
   minimal edit, apply it with retry, and surface failures through status or
   diagnostics.
   - Exercises: buffer snapshots, byte and character positions, stale revision
     retry, process job streams and futures, cancellation, timeouts, config and
     command scopes, save-trigger loops, undo behavior, and large-buffer
     latency.
   - Likely friction: edit positions, document identity checks, job output
     handling, and error mapping from formatter failures.
2. **Git gutter.** Show signs for added, changed, and deleted lines on the
   current buffer. Refresh from a background `git diff` job with debounce and
   cancellation when the buffer changes, saves, or closes.
   - Exercises: signs and decoration lifecycle, timers, buffer change events,
     async jobs and cancellation, process output parsing, file and process
     scopes, multiple buffers, untracked files, non-repositories, and large
     diffs.
   - Likely friction: sign update and cleanup, event ordering, and job
     cancellation without stale results.
3. **Fuzzy finder live grep and replace.** Expand the existing fuzzy-finder
   plugin with content search, preview, result selection, and multi-buffer
   replacement. File-name search remains its other mode.
   - Exercises: the existing overlay plus picker, preview, layout, pointer,
     and scrolling primitives only when blocked; async stream backpressure,
     focus, bulk edits, undo, cancellation, and large result sets.
   - Likely friction: live result volume, preview data ownership, pane layout
     and event routing, and applying many edits across buffers.
   - Plan: `docs/design/plugin-search.md`.
4. **Test and task panel.** Run a project command through the task or process
   API, show status and output in a panel or statusline, publish findings or
   diagnostics, and support cancellation and completion messages.
   - Exercises: `task.run` and process job differences, stream and future
     cleanup, panel and statusline lifecycle, diagnostics caps, task scope
     policy, and concurrent runs.
   - Likely friction: choosing between task and process APIs, output limits,
     and UI cleanup after cancel or exit.
5. **Network-backed helper, optional.** Call a configured HTTP endpoint with
   `net.connect`, show streamed output in an overlay, panel, or prompt, and
   handle cancellation and failures.
   - Exercises: network scopes and errors, async host calls, overlay and prompt
     focus, cancellation, and configuration without secret storage.
   - Likely friction: network error clarity, UI request ownership, and documenting
     that configuration files are not a secret vault.

Build each plugin using the public SDK and docs first. Workarounds are findings,
not something to hide in the plugin. Add at least one headless test covering the
main workflow, then use the plugin in the editor. Stop and fix blocker or major
findings before moving to the next plugin. If the same workaround appears in
two plugins, fix the shared cause instead of copying it.

The existing `markers` plugin stays a real external plugin for the install and
update path. Use it as a baseline for signed install, update prompts, and
decoration behavior instead of duplicating it here.

### 5. Width

API growth follows each stress plugin and port probe. It is not an expansion
project based on guesses. R6 starts with the UI primitives needed by the
fuzzy-finder search and replace workflows; later port probes add more evidence.
Accepted primitives are general mechanisms reused by later plugins.

An API request enters the queue only when:

- a named plugin and workflow are blocked or have an unacceptable workaround;
- the existing host API cannot express the need, not just the SDK helpers;
- the minimum new capability and scope are defined;
- the effect on sandboxing, compatibility, docs, and conformance is understood;
- no existing API can be adjusted or documented instead.

Accepted requests are added one at a time through a deliberate contract
revision, with metadata, registry entries, SDK exposure, docs, fixtures, and
conformance tests in the same change. Rejected requests are recorded with the
reason and the existing alternative. Do not add aliases or guesses about what
future plugins might need.

The [candidate UI primitives](#candidate-ui-primitives) below are notes for
this review, not queued requests.

## Findings log

Record findings here as stress plugins are built. Keep entries short and link
the PR that resolves them.

Severity: **blocker** means the plugin cannot work safely, or the editor can
freeze, crash, or lose data. **Major** means an expensive workaround or a
confusing failure. **Minor** means docs, naming, or small ergonomics.

Decision: host API, SDK helper, docs, harness, example, or no change.

A Deferred finding is recorded evidence, not a queued API request. It stays
here with its workaround until it blocks a named workflow or the same
workaround appears in a second plugin, then primitive triage or the width
review promotes it.

| ID | Source | Area | Finding | Severity | Decision | Status |
| --- | --- | --- | --- | --- | --- | --- |
| R1.4 | SDK-only release | Release proof | `kawi-plugin-sdk` 0.14.1 built a fresh crates.io scaffold and loaded and invoked it in released Kawi 0.1.0-alpha.2 (`kawi:plugin@0.14.0`). | None | No change | Verified 2026-12-22 |
| R2.2.1 | R2.2 audit | UI overlay focus | `ui.overlay_update` queues focus before checking that the overlay is active. Updating a closed overlay with an unconsumed close event returns `OVERLAY_NOT_FOUND` but leaves focus queued, so editor keys are swallowed until Esc or `:`. | Major | host API | Fixed |
| R2.2.2 | R2.2 audit | Callback and timer authorization | Queued autocmd and timer callbacks skip grant checks at execution and shutdown is asynchronous, so queued callbacks ahead of `Shutdown` run in the old session after stop or reload. Reload also leaves timers until the stopped event clears state, so a due timer can dispatch through the new host. | blocker | host API | Fixed |
| R2.3.1 | R2.3 audit | Component size limit | Manifest loading, inspection, and compilation read component bytes before the 64 MiB check; only `Session::open` checks metadata before reading and that can race a replacement. Enforce the size limit before every read. | blocker | host API | Fixed |
| R2.3.2 | R2.3 audit | Wasm aggregate limits | Wasmtime defaults permit 10,000 memories, tables, and instances per store while `WasmLimits` bounds each allocation only. Configure aggregate caps and cover exact-limit acceptance, over-limit rejection, and recovery. | blocker | host API | Fixed |
| R2.3.3 | R2.3 audit | Startup deadline | `Session::open` clears the call after instantiation without rejecting an expiration during `instantiate_async` or `Host_::new`, so a post-deadline success starts. Check expiry before clearing the call. | Major | host API | Fixed |
| R2.3.4 | R2.3 audit | Process cleanup | A synchronous `process.run` does not observe cancellation and then joins stdout/stderr readers indefinitely when descendants inherited those pipes after the direct child exits. The worker cannot run restart or shutdown. Bound or detach pipe reads and make process work cancellable. | Major | host API | Fixed |
| R2.3.5 | R2.3 audit | Worker shutdown | `handle.shutdown` performs a blocking send on the 64-command bounded channel; a full channel while the worker is blocked freezes the editor loop. Use a shutdown path that cannot block the caller. | blocker | host API | Fixed |
| R2.3.6 | R2.3 audit | Invocation queue expiry | `expire_queued` runs only on a poll or completed invocation and is not part of `pending_deadline`, so an idle editor never drops expired commands; expired entries retain the four slots and cause `QueueFull`. Schedule expiry wakeups and test them. | Major | host API | Fixed |
| R2.3.7 | R2.3 audit | Coalesced change cap | `queue_buffer_change` stores the first batch directly in an empty pending entry without enforcing `MAX_PENDING_CHANGES`; only later extensions are checked. Apply the 512-change cap to every stage. | Major | host API | Fixed |
| R3.1 | Fuzzy finder | Process spawn errors | `INVALID_PARAMS` conflates missing executable, failed spawn, invalid cwd, and malformed static arguments, so adapter fallback probes blindly and cannot classify the cause without message text. | Major | host API | Deferred |
| R3.2 | Fuzzy finder | Platform detection | No platform getter exists, so the fixed adapter order probes `find` before `where` and incurs one failed spawn on the other platform. | Minor | host API | Deferred |
| R3.3 | Fuzzy finder | Workspace path | No workspace getter exists. `$WORKSPACE` works for process cwd and relative-path prefixing, but the plugin cannot display or independently validate the workspace root. | Minor | no change | Deferred |
| R3.4 | Fuzzy finder | Path encoding | Process output is valid UTF-8 by the time the guest sees it; invalid filename bytes become replacement characters and cannot be opened faithfully. | Major | host API | Deferred |
| R3.5 | Fuzzy finder | Open and focus | Opening a buffer returns the active buffer but no window. Finding and focusing a displaying window needs a second call and can fail after the open has succeeded, with no rollback. | Minor | host API | Deferred |
| R3.6 | Fuzzy finder | Async streams | Dropping a job stream read can discard an already completed reply, and the SDK surface has no async select, so every in-flight future must be retained while waiting on another. | Major | SDK helper | Deferred |
| R3.7 | Fuzzy finder | Overlay geometry | Overlay waits are single-consumer, the host clamps layout, and committed height is available only at open; there is no resize event and the plugin cannot observe an externally shrunk terminal. | Minor | host API | Deferred |
| R3.8 | Fuzzy finder | Overlay content | Overlay updates carry only plain lines; there are no styled spans or match highlighting and no partial row update, so each change resends the full bounded row list. | Minor | host API | Deferred |
| R3.9 | Fuzzy finder | Path inspection | No stat, exists, or file-kind API exists. A failed open is the only probe and cannot distinguish a directory, missing path, or denied path. | Minor | host API | Deferred |
| R3.10 | Fuzzy finder | File enumeration | No file-walk API exists; the finder depends on external `rg`, `fd`, `find`, or `where` and is unavailable when none is installed. | Minor | no change | Deferred |
| R3.11 | Fuzzy finder | Keymap discovery | Plugin bindings execute but do not appear in the leader menu or pending-key helper. Pressing a plugin-only prefix such as `<leader>p` shows nothing, and there is no API to contribute helper rows, labels, or leader groups. Fixed in `5f999c71` without a contract change. | Minor | host API | Fixed |
| R3.12 | Fuzzy finder | Keymap helper labels | Helper rows come only from built-in tables, so a plugin binding that shadows a built-in leader sequence still displays the built-in label; built-in shadowing is not reported. Fixed in `5f999c71`; plugin-over-default shadowing is expected and does not warn. | Minor | host API | Fixed |
| R3.13 | Fuzzy finder | Job wake | A job terminal result that arrived before queued stream output drained did not wake a waiting stream read. Fixed in `ed181db6` without a contract change. | Major | host API | Fixed |
| R3.14 | Fuzzy finder | Frame wait | The app frame-budget wait did not poll plugin events, delaying queued overlay, job, and log events. Fixed in `070e34b1`. | Major | host API | Fixed |
| R3.15 | Fuzzy finder | Memory accounting | The host had no per-plugin memory accounting, so the forcing-wave memory gate needed a new accounting path. Added in `644514e3`. | Minor | harness | Fixed |
| R4.1 | Surround | Visual submode | `get-state` reports visual, visual-line, and visual-block selections as `visual`, so the plugin cannot detect or preserve the submode or reject block selections. It treats the reported range as linear and restores ordinary visual mode. | Major | host API | Deferred |
| R4.2 | Surround | Visual range end | A visual endpoint at line end cannot distinguish a linewise boundary from a charwise cursor in the last column. Both exclude the line ending, so the plugin cannot preserve that distinction when wrapping or restoring a range. | Minor | host API | Deferred |
| R4.3 | Surround | Selection orientation | `get-state` returns selection endpoints in document order, while `set-selection` treats its fields as anchor and head. Reversed restoration depends on that asymmetry, which is easy to misuse. | Minor | docs | Deferred |
| R4.4 | Surround | State reads | `get-state(true)` copies the whole buffer, and positions do not include line lengths. The plugin reads state without text and requests individual lines with `get-lines`; working out the scalar at an endpoint or advancing one UTF-8 column requires reading that line locally. | Minor | docs | Deferred |
| R4.5 | Surround | Command arguments | Runtime commands always receive trailing command-line text, even when the command takes no arguments. The plugin validates argument counts in the guest and rejects extra text. | Minor | docs | Deferred |
| R4.6 | Surround | Target API | No pending-key-sequence, text-object, or target-prompt API exists. Complete fixed-modifier chords and command-line delimiter arguments are the available capture surfaces; motion and text-object targets need a generic operator-pending proposal before go/no-go. Proposal: `docs/design/plugin-operator-pending.md`. | Major | host API | Deferred |
| R4.7 | Surround | Edit restoration | An edit and its cursor or selection restoration are separate host calls. If restoration fails after `apply-edit` succeeds, the delimiters stay applied and the plugin can only report the partial failure; undo can remove the edit. | Minor | no change | Deferred |
| R4.8 | Formatter | Pre-save hook | Kawi has no pre-save plugin hook. `file_saved` fires after the disk write, so plugins can only implement after-save formatting with a second save; built-in formatting covers synchronous format-on-save. | Minor | host API | Deferred |
| R4.9 | Formatter | Input cap | Background job stdin and each write are limited to 1 MiB, and there is no temp-file input mode. A plugin cannot format a larger stdin-only buffer without a plugin-managed file and `fs.write`. | Minor | no change | Deferred |
| R4.10 | Formatter | Non-reading input | Job input writes copy into a bounded host queue with `try_send` and a separate thread drains it. A formatter that never reads stdin still reached a 100 ms deadline in 115.558 ms, inside the 5000 ms invocation budget. | None | No change | Verified 2027-01-02 |
| R4.11 | Formatter | Job working directory | Process job cwd can be the workspace but not the active buffer's directory, so nested `rustfmt.toml` files are ignored. Arbitrary config paths are out of scope. | Minor | host API | Deferred |
| R4.12 | Formatter | Asynchronous retry | The SDK retry helper rebuilds edits synchronously and cannot rerun an asynchronous formatter. The plugin uses direct apply and its own bounded rerun loop. | Minor | SDK helper | Deferred |
| R4.13 | Formatter | Script executables | The Linux process sandbox grants execute permission to ELF commands and their ELF interpreters, but not to shebang interpreters. Script commands fail to start, so validation needs a compiled ELF shim. | Major | host API | Deferred |
| R4.14 | Formatter | Rustup toolchain access | A rustup-managed `rustfmt` resolves to the rustup proxy, which needs toolchains under `~/.rustup`. The sandbox grants the command prefix under `~/.cargo` and declared file scopes, not `~/.rustup`; standalone `/usr/bin/rustfmt` is the workaround. | Major | no change | Deferred |
| R5.1 | Git gutter | Capability list | The forcing-wave capability row omitted `editor.buffers`, which `buffer_enter` requires. The manifest already declared it. | Minor | docs | Fixed in #530 |
| R5.2 | Git gutter | Directory buffers | `BufferInfo` reports a file path for directory buffers, so the plugin cannot reject them before starting Git jobs. Exact path matching rejects them after the queries; an explicit buffer kind would avoid the work and make the boundary clear. | Minor | host API | Deferred |
| R5.3 | Git gutter | Process encoding | Process stdout reaches the guest as a lossy UTF-8 string, as in R3.4. The plugin cannot distinguish invalid bytes from a literal U+FFFD, so it rejects that character in paths and baseline text and clears signs; raw bytes or an encoding status would remove the false rejection. | Major | host API | Deferred |
| R5.4 | Git gutter | Process environment | Process environments can add or override variables but cannot remove inherited ones. A Kawi launched with `GIT_DIR`, `GIT_INDEX_FILE`, or other `GIT_*` overrides cannot be reset to a clean read-only Git environment by the plugin. | Major | host API | Deferred |
| R5.5 | Git gutter | Index changes | The host has no repository or index change event. External staging, reset, or commit leaves signs stale until the next edit, save, buffer entry, or restart; polling the index would add background work for every open buffer. | Major | host API | Deferred |
| R5.6 | Git gutter | Root parsing | Git repository discovery has no NUL-delimited output mode, so a repository root containing LF cannot be parsed safely and is rejected. | Minor | no change | Deferred |
| R5.7 | Git gutter | Size errors | Host size-limit errors return the generic internal RPC error, so diagnostics cannot distinguish an oversized response from an internal failure. The plugin does not need the distinction for its failure handling. | Minor | host API | Deferred |

## Candidate UI primitives

Status: investigation queue for R6 and later width reviews, not approved API.
The search plugin attempts existing compositions first; nothing here is
approved or specified until a named workflow is blocked and the findings log
records what failed.

The contract should expose general mechanisms, not finished features. A preview
pane, file picker, icon row, syntax-highlighted view, log viewer, click target,
and two-axis scroll region are compositions of a few primitives. Adding
`ui.preview`, `ui.icon`, `ui.syntax-highlight`, `ui.mouse`, or
`ui.horizontal-scroll` would freeze each composition into WIT, multiply
capabilities, and repeat layout and event rules. General API guidance prefers
generalized entities and granular capabilities composed into workflows over
use-case-specific APIs ([Zalando API First][zalando], [AEP granular use
cases][aep]). TUI libraries draw the same boundary between a cell buffer and
rectangle, layered areas, a clipped scroll area with a two-axis offset, and
pointer interaction ([Ratatui Buffer][ratatui-buffer], [egui Area][egui-area],
[egui ScrollArea][egui-scroll]). The native picker plans already apply that
split to list and preview panes (`picker-float-window.md`,
`picker-preview-scroll.md`, `picker-horizontal-scroll.md`).

Keep ownership separate:

- Host: terminal cells, theme resolution, display width, clipping, focus and
  topmost hit testing, real input, geometry, and resource limits.
- Plugin: content, pane layout, viewport origin, cursor and selection state,
  and the action each pane takes for an event.
- Content access: existing path, buffer, and capability scopes still decide
  what can be read; a surface handle grants no extra access.

| Primitive | Smallest shape to explore | Composes | Current gap |
| --- | --- | --- | --- |
| Surface, panes, and focus | A rectangular output target with placement, desired size, resolved cell rect, clip rect, visibility, stacking order, optional focus, and geometry or close events. Panes are plugin-owned rectangles inside a surface, not host widgets. | Preview and list splits, panels, popovers, status areas, dialogs | `ui-overlay` is a titled list with key and paste input. `ui-panel` lets the host own focus, scroll keys, and wheel handling, with no raw input. Neither exposes generic pane geometry, stacking, focus events, or post-open resize. |
| Viewport and navigation state | A surface-local 2D view over logical content: row and column origin in display cells, resolved visible bounds, clamping, reveal for a cursor or selection, and mapping from a cell to content coordinates. Cursor and selection ranges stay in content coordinates. | Vertical and horizontal scrolling, list selection, preview follow, log views, mouse hit mapping | Overlay exposes one vertical `scroll` row offset and a selected row. There is no horizontal origin, explicit visible range, resize update, or cell-to-content mapping. |
| Styled text, spans, and glyphs | Lines of styled spans carrying semantic theme roles or highlight-group references plus text attributes. The host resolves theme colors, measures display width with tabs and wide graphemes, clips safely, and provides glyph width plus fallback or alternate text where a terminal cannot render a glyph. | Syntax-highlighted previews, icon rows, match highlights, selections, wide-character-safe layouts | Surface spans accept only the six-value `decoration-style` enum. Editor decorations can name highlight groups, but surfaces cannot. There is no surface-level width measurement or glyph fallback rule. |
| Content source | A read-only line source for plugin text, files, or an editor buffer snapshot with revision and bounded range reads. A viewport requests or refreshes the visible range instead of resending all lines. | Large previews, diffs, logs, live buffer views, sparse loading | Overlay updates carry the complete line list. `editor-buffers.get-lines` exists, but surfaces have no bound source, revision, or bounded visible-range refresh. |
| Input events | Per-surface stream with key, paste, focus or blur, pointer enter/move/leave/press/release/drag, two-axis wheel, resize, and close. Coordinates are surface-local cells; a drag keeps capture until release or cancel. Only real host input is delivered under the existing owner and focus checks. | Click selection, double click, drag, vertical or horizontal wheel, pane focus, live relayout | Overlay waits yield key, paste, or close only. There is no pointer, two-axis wheel, resize, or focus event. |

The features follow from composition:

- Preview binds a read-only content source to a viewport in a non-focusable
  pane; selection changes the source or revision, and wheel events move that
  pane's origin.
- Icons are glyph spans with measured width and fallback or alternate text; the
  plugin chooses the icon set.
- Syntax highlighting emits styled spans with theme highlight groups; parsing
  and theme selection stay out of the contract.
- Mouse selection and scrolling hit test the event coordinate against the
  plugin's pane rectangles, update that pane's viewport or selection, and keep
  other panes independent.

Bounds and cleanup follow existing contract rules: cap surface lines, spans,
source ranges, and event queues; clamp coordinates and geometry before use;
drop subscriptions and sources with the surface; and add capabilities, denial
tests, metadata, docs, and conformance coverage only in the deliberate revision
that implements a proven need. Existing overlay, panel, and picker interfaces
stay unchanged until such a revision wraps or replaces shared behavior without
adding speculative aliases.

[zalando]: https://github.com/zalando/restful-api-guidelines/blob/main/chapters/design-principles.adoc
[aep]: https://aep.dev/5/
[ratatui-buffer]: https://docs.rs/ratatui/latest/ratatui/buffer/struct.Buffer.html
[egui-area]: https://docs.rs/egui/latest/egui/containers/struct.Area.html
[egui-scroll]: https://docs.rs/egui/latest/egui/containers/struct.ScrollArea.html

## Roadmap

Each milestone is a series of small PRs. Do not keep one branch open across
milestones.

| Milestone | Scope | Exit criteria |
| --- | --- | --- |
| R0 | Accept this plan and mark Phase 4 postponed in `plugin-v2.md`. | This document is linked from `plugin-v2.md`. |
| R1 | Compatibility policy, SDK/WIT version decoupling and bump guard, version fixtures, load errors, contract checklist. | SDK and WIT versions release independently with enforced contract bumps and an SDK-only release proven in supporting released Kawi; current and old fixtures behave as documented; policy is published. |
| R2 | Safety matrix and gap fixes. | No unexplained matrix gaps; high and medium findings closed or accepted in writing. |
| R3 | Headless test harness, template test, error message pass, authoring docs. | Template plugin can test, build, inspect, and run headlessly. |
| R4 | Formatter stress plugin and triage. | Formatter is usable; findings logged; blockers fixed or split into slices. |
| R5 | Git gutter stress plugin and triage. | Git gutter is usable; findings logged and handled. |
| R6 | Fuzzy finder live grep, preview, and replace, plus plugin-driven UI primitives. | Live grep, preview, and replace are usable with keyboard access; blocked UI workflows have accepted, deferred, or rejected general primitives with evidence; findings logged and handled. |
| R7 | Task panel stress plugin and triage. | Task panel is usable; findings logged and handled. |
| R8 | More Neovim-style plugin port probes, remaining primitive expansions, optional network helper, and width review. | Selected ports work in real Kawi and pass their headless and performance gates; every blocker is resolved or deferred with evidence; accepted API requests are either scheduled or implemented one per PR; rejected requests are documented. |
| R9 | Reassess Phase 4. | Decide when to resume P4.1 through P4.5 based on the findings and contract state. Do not declare stability without all criteria. |

## Phase 4 relationship

Phase 4 remains a prerequisite for stabilization and is not canceled. This plan
changes its order:

- P4.1 non-Rust SDK and shared conformance kit stay postponed.
- P4.2 external dogfooding stays postponed. Stress plugins are internal API
  probes, not the external release-cycle dogfooding that P4.2 requires.
- P4.3 security review stays postponed, though the safety workstream should
  leave it a cleaner starting point.
- P4.4 size and startup CI budget stays postponed.
- P4.5 deprecation policy stays postponed. The version compatibility part of the
  policy is pulled into R1 so the Rust path has clear rules now.

Revisit Phase 4 after R8 or earlier if stress plugin findings show the contract
needs it.
