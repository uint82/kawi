# Fuzzy finder plugin plan

Status: implemented baseline for the first slice in
`docs/design/plugin-forcing-wave.md`. The R6 expansion into live grep, preview,
and replace is planned in `docs/design/plugin-search.md`. The baseline uses
the `kawi:plugin@0.15.0` contract and adds no host function, WIT change, or
edit, undo, or event-loop redesign. A missing interface or a required host
change stops implementation and becomes a separate architecture proposal.

## Outcome

`find-files` opens a focused overlay, lists workspace files as a background
job returns them, filters and ranks them for the current query, and opens the
selected file in a focused window. Escape, Ctrl-c, `:`, or focus loss closes
the overlay and terminates the list job. It has no preview, multi-select,
grep, resume, sorter picker, or query history.

The plugin is `examples/plugins/fuzzy-finder`. It is an independent crate,
outside the root workspace, using the published SDK 0.15.0 contract with no
extra dependencies. Its manifest name is `fuzzy-finder`, and it registers the
runtime command `find-files`, exposed as `fuzzy-finder.find-files`, and the
normal-mode binding `<leader>pf`.

Startup activation runs `init` so both runtime extensions exist before the
first key. A conflicting user mapping leaves the command registered and
reports the keymap warning with `ui.message`. A failed command registration
means no keymap is attempted. Stop, restart, and disable remove both; the
plugin does not unregister them itself.

## Capabilities

The manifest declares only:

| Capability | Declaration | Use |
| --- | --- | --- |
| `editor.commands` | `true` | Register `find-files` |
| `editor.keymaps` | `true` | Bind `<leader>pf` |
| `ui.overlay` | `true` | Prompt, rows, status, key and paste events |
| `ui.message` | `true` | Registration warning and errors with no open overlay |
| `process.spawn` | commands `rg`, `fd`, `fdfind`, `find`, `where` | List jobs |
| `fs.read` | paths `$WORKSPACE` | Child-process access to workspace files |
| `editor.buffers.write` | paths `$WORKSPACE` | Open a selected path |
| `editor.windows` | `true` | Find and focus the selected buffer's window |

Child-process access needs an explicit read scope: `$WORKSPACE` makes the
workspace readable to the listing job sandbox. The plugin declares no direct
read, write, edit, filesystem, decoration, task, or network capability beyond
these declarations. `ui-picker` is static, so it cannot apply query changes
while it is open. The overlay is the only live surface.

## Interaction and close behavior

The overlay has a display-safe title, result rows, and one status line. The
title contains the prefix `Find Files: ` and the display-safe tail of the
query, ending at a UTF-8 boundary within 256 bytes. The tail remains visible
when a long query overflows the title. Result rows are one path each. Status
carries the match count, shown position, loading state, and any truncation
warning within 256 bytes.

Text and paste events edit the query. Character keys with Control, Alt,
Super, Hyper, or Meta are not text; Shift is allowed. Printable characters
from `KeyEvent.text` take priority over the key symbol, so keyboard layout
text is respected. Control characters are ignored in key text and paste.
Query input is capped at 1024 UTF-8 bytes; input past the cap is ignored and
status reports the limit. Backspace removes one Unicode scalar value.
Ctrl-u clears the query at every cursor position, including an empty query.

The host intercepts Escape and Ctrl-c and closes the overlay. The plugin also
handles a delivered Escape key for completion. `:` is host command input, not
a query character, and closes with the `command` reason. Losing foreground
focus closes with `focus-lost`. A plugin close uses `plugin`. The plugin never
intercepts a close event to delay it.

Up, Down, Ctrl-p, and Ctrl-n move the selected row by one and clamp at both
ends. PageUp and PageDown move by the visible page and clamp. Enter accepts
only when a current-generation row is selected. Moving selection never changes
the query or restarts enumeration.

| Event | Result |
| --- | --- |
| Query edit | Replace old rows with the new query state, clear selection and scroll, reset filtering state |
| Escape, Ctrl-c, `:` , focus loss | Stop the list job, drop waits, close if still open, return |
| Enter with no selected row | Keep the overlay open and wait |
| Enter on an open failure | Keep the overlay, retain the current rows, show the failure in status |
| Enter on success | Stop the job, open, focus, close with `plugin`, return |
| Job failure with rows | Keep the overlay and rows, stop the job, mark the list incomplete |
| Job failure without rows | Stop the job, close the overlay, report safely |
| Overlay protocol error | Stop the job, drop waits, close if needed, report safely |
| Stop, reload, plugin failure | Host removes overlay and terminates owned jobs; no guest cleanup is required for correctness |

Opening a directory or an out-of-scope path can fail. The denied call itself
must not alter editor state. The plugin leaves the overlay open after a failed
open so another row remains available. It reports the failure without echoing
unsafe host text in a raw control sequence.

## Enumeration

One enumeration job is independent of the query. Query edits do not restart
the file walker; they discard filter results and re-filter the stored
candidates. This avoids restarting process and discovery work per key.

Adapters are tried in this order until one starts:

1. `rg --files --color never --null`
2. `fd --type f --color never --print0`
3. `fdfind --type f --color never --print0`
4. `find . -type f -not -path */.* -print0`
5. `where /r . *`

Each job uses `$WORKSPACE` as `cwd`, no shell, no stdin, and no extra
environment entries. The last adapter exists for Windows and the POSIX one
for Unix. There is no platform getter in the contract, so the find attempt
precedes where; on Windows the built-in find fails with no candidates and the
plugin advances to where. The extra failed probe is reported as contract
friction rather than hidden by platform-dependent code.

The NUL adapters preserve newlines, carriage returns, tabs, and spaces in
filenames. The where adapter uses CRLF records and removes one record-ending
carriage return. Chunks can split a record, delimiter, or multibyte character.
The parser keeps only an incomplete record of bounded path size across chunks
and never treats chunk boundaries as record boundaries.

A record is discarded if it is empty or exceeds 4096 bytes. One leading `./`
or `.\` is removed from a relative record. No other lexical cleanup occurs:
parent segments and unusual names remain for host canonicalization and scope
checks. Duplicate records remain separate rows. Stderr is consumed but never
parsed as paths. Candidate count is capped at 200,000 and total path arena
bytes at 8 MiB, matching the host's per-job output budget. Host truncation,
record overflow, count overflow, or arena overflow sets one stable warning.

A missing executable, failed spawn, invalid working directory, and bad
arguments all arrive as `INVALID_PARAMS`; the host does not expose structured
causes. Message text is never inspected. Before any candidate exists, the
plugin tries the next adapter for `INVALID_PARAMS` and for a terminal
unsuccessful exit with no accepted record. The latter lets a wrong built-in
tool, such as `find` on Windows, fall through to `where`. Once a candidate
exists, or for `CAPABILITY_DENIED`, `JOB_LIMIT`, cancellation, or an
intermediate failure, fallback stops and preserves accepted results. A
successful zero-result exit is not an adapter failure. If no adapter succeeds,
no overlay opens and a generic install-a-lister message is shown.

The job event stream and terminal future are both retained and consumed. Output
events stop before the terminal result, but buffered output can still remain,
so a clean end requires the stream to end, not only the terminal result.
Dropping a stream requests cancellation, so neither future is recreated or
dropped while it is still needed. Close, Enter, protocol error, and fallback
call `kill` for an opened job and then drop both futures. Host cleanup also
covers stop and timeout.

## Ranking and filtering

Ranking matches Telescope's default `get_fzy_sorter`, not an edit-distance or
substring score:

- Matching is byte-based and ASCII case-insensitive only. Unicode scalars are
  not normalized or case-folded.
- A query is a subsequence of the path for `has_match`. An empty query matches
  every candidate.
- Scores use the fzy constants and dynamic program: leading, trailing, and
  inner gap penalties, consecutive match reward, and slash, word-boundary,
  capital, and dot bonuses. Empty queries, empty paths, and either side over
  1024 bytes have no computed score and use the sorter's worst score.
- The sorter score is `1 / (fzy_score + 10.25)`. Lower is better, an exact
  match has score 0, and the minimum score maps to 1.
- Equal scores break by path byte length ascending, then discovery ordinal
  ascending. Empty queries therefore show shorter paths first, as the
  Telescope sorter does, not raw discovery order.

The filter keeps a 1000-entry heap for the best current results and a total
match count for everything seen. A path is scored with rolling rows, not a
full query-by-path matrix. The query and path limits bound worst-case work;
the path is matched over its full accepted length, while only paths and
queries up to 1024 bytes run the scoring program. Results over the best 1000
still increment the total but allocate no display row.

Every query edit increments a generation, clears the previous filter rows and
selection, and starts filtering generation `g` from the first candidate.
Filtering consumes bounded candidate slices and updates the top-1000 heap;
display rows are sorted only when a paint needs them. A cached cursor lets
newly arrived enumeration candidates continue the current generation without
restarting. A stale generation is dropped at the next slice boundary and can
never publish rows or satisfy Enter. The driver checks its held overlay wait
and job stream after each bounded slice, so a queued query or close event
preempts further work. It never starts a second wait on an overlay while one
is pending. When only local filtering remains and no host event is pending,
the bounded pass completes before the invocation returns to the host; there is
no timer or helper job.

Only the current generation publishes. A visible partial result can be
accepted, because every displayed row already matches the current query. The
query edit's own paint runs one bounded slice: if it produces matches, that
paint replaces the old rows with the new title, status, and results; otherwise
it publishes the empty row list with filtering or completion status. Later
slices publish only on the first result change and on completion, with the
current rows when the heap changed after that first publish. This removes
stale rows in the same committed update without sorting and publishing rows
for every intermediate slice.

## Bounded rows, scrolling, and display

The overlay requests default dimensions within the host bounds and records
the committed height from the open result. One update contains at most 1000
result lines, each at most 4096 bytes, with 1 MiB aggregate line content. The
plugin itself keeps each display path at or below 1000 escaped bytes, so a
full 1000-row update stays below 1 MiB even before accounting for row prefixes
or future decorations.

A path display is generated from original candidate bytes. C0 and C1 control
characters, line separators, escape sequences, and bidirectional formatting
characters are replaced by visible escapes instead of being removed. A
literal backslash is escaped so the display is unambiguous. Display clipping
happens on a UTF-8 boundary and appends an ASCII marker. The raw stored path,
not the escaped or clipped display path, is what Enter opens. This prevents a
filename from hiding text, changing terminal state, or looking identical to a
different path.

The plugin computes the page from the committed height minus the host's two
border rows. It clamps `selected` to the current row range and `scroll` to the
range where the selected row is visible. On every selection, result shrink,
or query clear it sends both values. The renderer does not clamp them. The
normal terminal size and the requested dimensions are the layout contract;
there is no resize callback, so an externally shrunk terminal can render fewer
rows until the overlay is reopened or closed by focus loss.

When the query changes, old lines disappear from the same update that changes
the title and status. The plugin builds and drops display strings per update
instead of retaining a second copy of every escaped row. Loading, partial,
complete, and truncated states are distinguished by status text, not by a
special style or row.

## Opening and focus

Enter resolves the selected row to its original stored path. The plugin does
not read file contents or check existence. It classifies a path as absolute
only by syntax: a leading slash, a drive letter followed by a slash or
backslash, or a UNC-style double separator. It passes absolute paths unchanged.
Otherwise it prefixes the record with `$WORKSPACE/`. A filename containing a
dollar sign stays in the suffix and is not expanded again. Host path
canonicalization and the declared `$WORKSPACE` scope remain the authority for
rejecting traversal, symlink escapes, and foreign absolute paths.

The opening order is:

1. Stop the list job and drop its futures.
2. Call `editor.buffers.write.open` with the classified path.
3. Read the returned active buffer identity. Through `editor.windows.list_windows`,
   find a window displaying that buffer and focus it when it is not already
   focused.
4. Close the plugin overlay with reason `plugin` and return.

Opening a file already makes it current in the active window. The explicit
list and focus step is still required: it exercises the focus capability and
verifies that the selected buffer is visible even if opening did not change
window focus. If the focus call fails after a successful open, the buffer
change remains and the plugin reports the failure rather than claiming a
rollback. If focus changes and the host has already closed the overlay with
`focus-lost`, the final close is tolerated as already closed.

## Failure and cleanup rules

Every host result is checked. Capability denial, invalid parameters, missing
handles, and closed overlays are handled explicitly and are never converted
into an empty path or success. Protocol failures from the overlay stream end
the session. A job failure with existing results keeps them and marks the
enumeration incomplete; Enter can still open a valid row. A job failure with
no rows closes the overlay and reports the failure.

Cleanup is idempotent and runs on every exit path that occurs while the guest
still owns the session. It kills an open job if present, drops the held overlay
wait and job futures, closes the overlay only if still open, and reports at
most one terminal message when no overlay remains. Cleanup attempts do not
short-circuit when an earlier host call fails. On cancellation or plugin stop,
host cleanup is authoritative and kills jobs and closes overlays even if the
guest never processes another instruction.

Paths are never echoed through messages as raw controls. Process stderr is
ignored because it can contain terminal escapes and unbounded diagnostics.
Host-provided error messages are passed only to overlays or status messages,
which sanitize them at the host boundary, and are length-bounded by the
plugin.

## Module layout

The example crate separates pure behavior, which can be unit-tested without a
WASM host, from the WIT adapter:

- `lib.rs`: lifecycle exports, capability declarations, runtime command and
  keymap registration, and dispatch to one session.
- `query.rs`: text filtering, scalar removal, caps, and query state.
- `fzy.rs`: ASCII byte matching, fzy score, tiebreak total order.
- `adapter.rs`: adapter table, static arguments, framing mode, and fallback
  classification from structured outcomes.
- `parser.rs`: incremental buffered record parsing, path normalization, and
  truncation flags.
- `candidates.rs`: bounded arena, spans, count, and duplicate-preserving
  indexing.
- `filter.rs`: generation state, bounded slices, rolling-matrix scoring, and
  top-1000 heap.
- `display.rs`: escaping, clipping, title, status, and row construction.
- `target.rs`: absolute syntax classification, workspace prefixing, and
  no-expansion rules.
- `session.rs`: the only asynchronous host-driving loop, including held
  futures, key handling, publishes, open sequence, and cleanup.

No module owns both policy and host I/O. The pure modules have no WASM runtime
dependencies, and no production trait layer is added only for testing.

## Test harness and coverage

The fuzzy finder is the first consumer of two cooperating test layers, built
with this slice. Reusable pieces stay in test modules. A helper moves into a
shared location only when another slice uses it.

### Pure example tests

These are fast native tests in the example crate, with no Kawi process:

- Fzy parity vectors cover case folding, gap and boundary bonuses, consecutive
  runs, exact matches, empty input, overlong input, ties, byte lengths, and
  non-ASCII bytes. Ranking tests compare orders and stable tie behavior, not
  incidental intermediate values.
- Parser tests split every record and delimiter at every byte boundary. They
  cover NUL filenames containing newlines, CRLF only, missing final delimiters,
  oversized records without unbounded buffering, and truncation flags.
- Filter tests inject generation changes between slices and prove no stale row
  is emitted, an old generation cannot accept, new candidates continue, match
  totals remain correct, and only 1000 entries allocate.
- Bounds tests reach each candidate, arena, query, row, and overlay cap. They
  check selected-row and scroll invariants after clearing, shrinking, and
  paging.
- Display tests cover every control family, bidi controls, backslash, escaping
  around UTF-8 boundaries, clipped paths, and raw-versus-display identity.
- Target tests cover Unix, drive, UNC, rooted, dotted, unusual-name, and
  foreign-path syntax. They prove no suffix is expanded and that host rejection
  maps to an open failure without mutation.
- Adapter policy tests exhaust the structured spawn, denial, limit, and
  terminal outcomes, including the indistinguishable `INVALID_PARAMS` cases.

### Scripted protocol harness

`crates/kawi-plugin/tests/conformance` already scripts host replies, emitted
events, and denials for fixture components. Extend its scenario vocabulary and
add focused scenarios for the interactions this slice first combines:

- one pending overlay wait alongside a pending job stream read, with replies
  delivered in either order and duplicate wait rejected as `UI_BUSY`;
- overlay paste, every close reason, close while a job read is pending, and no
  update accepted after close;
- stream output in split UTF-8 and NUL frames, terminal-before-drain ordering,
  truncation, kill, dropped-stream cancellation, and held futures not losing a
  completed reply;
- denied overlay, spawn, job, and open calls with assertions that the fixture
  performs no dependent call and emits no mutation.

These scenarios test the host contract at the plugin boundary. They do not
duplicate editor state or replace app tests.

### Scripted app harness

Add a narrow test-only driver under `crates/kawi/src/app/plugin/tests/`. It
wraps the real `App` and host, loads a component and temporary workspace,
constructs snapshots, schedules input and paste, advances plugin polling until
an observable condition, and exposes the visible overlay, active buffer, and
focused window. Actions are explicit test steps, not a background fake host.
It reuses the current wait, load, capability-gate, and temp-directory helpers.

The fuzzy finder tests load the built example component and exercise real
Kawi state:

- command and `<leader>pf` start the same overlay, typing and paste update it,
  selection and scrolling clamp, and cleanup removes nothing unrelated;
- NUL-framed files with spaces, quotes, newlines, tabs, and long names display
  escaped and open using their exact stored paths;
- a relative path resolves inside the workspace, an absolute path inside it
  opens, and traversal, symlinks leaving it, and foreign paths are rejected by
  the host without changing the active buffer or window;
- every close reason kills the job and leaves no overlay, open stream, or
  terminal work after the next editor turn;
- a query change hides rows in the same committed update, old results never
  reappear, and Enter after the change accepts only a new-generation row;
- a selected row opens into the active window; if another window displays the
  same buffer, focus moves to it through the focus API;
- adapters are tested with an available system lister for normal flows and with
  structured outcome injection for missing, denied, failed, empty, truncated,
  and late-output cases. Ordinary tests do not depend on rg or fd being
  installed; Unix has the platform find and Windows has where.

For each newly used capability, revoke it in a separate app test, invoke the
plugin through the real command path, and compare snapshots of buffer ids and
text, active window focus, overlay presence, and open job count. Denial of a
call must not produce its intended mutation. Expected diagnostic messages are
not counted as mutations. The overlay-denied case also proves an already
started job is killed; the spawn-denied case proves no overlay is left behind;
the buffer-open-denied case proves no buffer or focus changes.

### Gate workload

The 100k-file benchmark is a release-only harness run, not a normal test. It
generates a deterministic tmpfs workspace of 100,000 regular files with nested
directories and varied names whose listing fits the host output cap, warms
the cache, and uses the actual built example in release Kawi. It records:

- first result after the command and after a keypress on a warm cache, from
  input timestamp to host-visible overlay commit;
- keypress-to-visible-commit p99 for at least 1,000 scripted navigation keys
  and 1,000 scripted query keys with the plugin, each compared with the same
  paced keys on the baseline, using the real terminal loop rather than only
  polling app state. Each sampled key is sent after a deterministic
  pseudo-random 20-40 ms pause, so plugin work cannot hide inside the
  editor's 16 ms frame wait. Navigation samples alternate Down and Up; query
  samples alternate typing and deleting a character in the finder, and the
  baseline edit samples do the same in an insert-mode buffer;
- elapsed time from a query change to stale work stopping and no stale row
  being committed, including a deliberately expensive query;
- peak guest linear memory and host-side job, event, and overlay storage for
  the plugin, compared with the combined 64 MB budget.

The harness asserts the forcing-wave limits on the named machine, runs three
times, and reports the worst result. The corpus and generated configuration
are not committed. Timing assertions stay out of ordinary tests.

### Verified gate results

Recorded on 2026-12-28 at commit `8c7f8420` on the
[forcing-wave test machine](plugin-forcing-wave.md#test-machine-and-files),
with normal desktop processes running. The harness ran three times over the
warm 100,000-file tmpfs corpus with 1,000 samples per key workload and run:

```sh
cargo test --release -p kawi --test fuzzy_gate -- --ignored --nocapture --test-threads=1
```

All limits passed on the worst run. Worst values are selected independently
per metric, so a plugin reference and its baseline reference can come from
different runs.

| Metric | Worst of 3 | Limit |
| --- | ---: | ---: |
| First result after command | 21.046 ms | <= 100 ms |
| First result after keypress | 21.402 ms | <= 100 ms |
| Plugin navigation p99 | 5.113 ms | reference |
| Baseline navigation p99 | 4.082 ms | reference |
| Added navigation p99 | 1.226 ms | <= 5 ms |
| Plugin query p99 | 6.778 ms | reference |
| Baseline edit p99 | 4.597 ms | reference |
| Added query p99 | 3.210 ms | <= 5 ms |
| Stale cancellation | 3.732 ms | <= 50 ms |
| Peak plugin memory | 25.07 MiB (26,282,824 bytes) | < 64 MiB |

The peak memory total was 13,172,736 guest bytes, 9,866,146 job bytes,
3,197,896 event bytes, and 46,046 overlay bytes.

A sensitivity check inserted a temporary 8 ms busy wait into the finder's
overlay key handling. One gate run failed at the navigation limit: plugin
navigation p99 was 11.531 ms against a 1.870 ms baseline, so added navigation
p99 was 9.661 ms; added query p99 was 12.351 ms (plugin 14.445 ms, baseline
edit 2.094 ms), and stale cancellation was 10.159 ms. The temporary delay was
removed and the component rebuilt before the verified run above.

### Latency findings

The paced measurements exposed the host and guest paths that were adding
latency on top of the measured work:

- The editor waited out the 16 ms frame interval before redrawing input even
  when a user event had arrived; input-triggered redraws now skip that
  budget.
- `ui.overlay_wait` was treated as a mutating call that requested a redraw,
  and overlay keys were marked as needing an immediate redraw before the
  plugin answered. Registering a wait and keys forwarded to a focused overlay
  no longer request a redraw; Escape, Ctrl-c, and `:` still redraw
  immediately.
- A deferred editor sync timer could complete on an early unrelated wake,
  because timeout completion compared the requested timeout instead of
  elapsed wait time.
- The finder now defers sorting top results until a paint needs them, runs
  one bounded slice on a query edit, and publishes only the first result
  slice and final completion instead of repainting every filtering slice.

## Implementation order

1. Add the independent example crate, manifest, runtime registration, and
   startup activation. Prove command and keymap creation, conflict handling,
   and removal on stop.
2. Implement and test query, fzy, parser, candidate limits, ranking, display,
   target classification, and adapter policy as pure modules.
3. Add the session driver with one held overlay wait and stream future, job
   termination, generation cancellation, and bounded publishing.
4. Add protocol conformance scenarios, then the app driver and real-component
   integration, denial, cleanup, path-scope, and interaction tests.
5. Build the released example component, run the gate workload, record
   latency and memory, and tune only bounded slice sizes and display budgets.
   Do not relax a forcing-wave limit without changing the forcing-wave design.

## Contract findings to carry forward

These are existing limitations to document from the slice, not reasons to add
plugin-specific host functions:

- A failed spawn, missing executable, invalid cwd, and malformed static
  arguments are all `INVALID_PARAMS`; fallback is a policy choice over an
  intentionally coarse error.
- The process output is valid UTF-8 by the time the guest sees it. Chunk
  assembly preserves multibyte characters, but invalid filename bytes are
  already replacement characters and cannot be opened faithfully.
- There is no platform getter, so Windows and Unix adapters are probed without
  a reliable platform test. The fixed fallback order contains the extra probe.
- There is no workspace getter. `$WORKSPACE` works for process `cwd` and as the
  prefix for opening a relative result, but the plugin cannot display or
  independently validate the workspace path.
- Opening a buffer does not return a window. Finding the displaying window and
  focusing it requires a second host call and can fail after the open has
  succeeded.
- Dropping a stream read can discard an already completed reply. Retention of
  every in-flight future is mandatory, and there is no async select operation
  in the SDK surface used by this plugin.
- The async process-job host integration needed an internal wake fix when the
  terminal result arrived before queued stream output drained. The fix in
  `crates/kawi-plugin/src/wasm/operation.rs` changes no WIT or public host
  contract.
- Overlay waits are single-consumer per overlay, and the host, not the guest,
  clamps most layout. Committed height is available only at open; a terminal
  resize is not observable while the overlay remains focused.
