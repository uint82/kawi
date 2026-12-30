# Git gutter plugin plan

Status: Implemented, 2026-12-31, for the third slice in
`docs/design/plugin-forcing-wave.md`. The resolved-path contract and
background job callbacks are implemented in `kawi:plugin@0.16.0`. The
read-only Git plumbing departure below was approved on 2026-12-31. The plan
adds no other plugin-specific host function or edit, undo, or event-loop
redesign. If implementation needs any other interface or host change, it stops
and becomes a separate architecture proposal.

## Outcome

Git gutter shows unstaged changes for the active buffer in the sign column.
It compares the buffer text with the Git index blob and marks added, changed,
deleted, top-deleted, changed-and-deleted, and untracked lines. Signs refresh
after edits, saves, and active-buffer entry. The active buffer's unsaved text
is included in the comparison.

The plugin is `examples/plugins/git-gutter`. It is an independent crate outside
the root workspace, built against the SDK contract that supplies resolved
buffer paths. Its only third-party dependency is `similar` 2, with the
`wasm32_web_time` feature enabled so its deadline is not disabled in the wasm
guest. Its manifest name is `git-gutter`, and activation runs `init`.
Stop, restart, and disable are host-owned and remove timers, jobs, autocmds,
and decorations.

The plugin shows only unstaged changes relative to the index. A staged-only
change has no signs. Staging, resetting, committing, or changing the index
from another process does not produce an event in the contract, so signs may
remain unchanged until the next edit, save, buffer entry, or restart.

Diagnostics outrank plugin signs, and plugin signs outrank built-in Git signs
on rows where this plugin emits a sign. Rows without a plugin sign can still
show a built-in Git sign. Built-in Git signs default to off, but many starter
configurations enable `git_signs`, and built-in signs include staged changes.
To avoid duplicate marks and staged signs alongside this plugin, keep
`git_signs = false`. The plugin has no setting or command to disable built-in
signs.

## Departures from forcing-wave

`docs/design/plugin-forcing-wave.md` describes the Git gutter slice as running
`git diff` asynchronously and cancelling old jobs. One difference was approved
on 2026-12-31:

- It reads the index with `rev-parse`, `ls-files`, and `cat-file` instead of
  running `git diff`. This lets it diff unsaved buffer text against the index
  and use the same line semantics as built-in Git signs. `git diff` compares
  the index with the file on disk, so including unsaved edits would require
  writing the buffer or a temporary file. Reading the index blob and diffing
  it against the buffer keeps both sides in memory.

Git commands run as cancellable background jobs. A new refresh, edit, save,
buffer entry, or close kills the active job. Callbacks only advance the
refresh state machine and never block on child output. The 5 ms p99 latency
and 64 MB memory limits remain gates; if this design cannot pass them, stop
instead of relaxing the limits.

## Capabilities

The manifest declares only:

| Capability | Declaration | Use |
| --- | --- | --- |
| `editor.autocmds` | `true` | Subscribe to buffer, save, and close events |
| `editor.schedule` | `true` | Debounce edits and schedule immediate refreshes |
| `editor.read` | `true` | Read active state, full buffer text, and line counts |
| `editor.buffers` | `true` | Receive `buffer_enter` events |
| `editor.decorations` | `true` | Publish sign decorations |
| `process.spawn` | `commands = ["git"]` | Run read-only Git plumbing commands |
| `fs.read` | `paths = ["$WORKSPACE"]` | Let Git processes read workspace files |

It declares no `editor.write`, `ui.message`, `fs.write`, or window
capability. Background failures clear signs silently; the plugin does not
report them in the UI.

`buffer_enter` requires `editor.buffers`, while the forcing-wave capability row
lists only `editor.autocmds`, `editor.schedule`, `editor.read`,
`editor.decorations`, `process.spawn`, and `fs.read`. The manifest declares
`editor.buffers` for the subscription. It makes no `editor-buffers.get` calls.

## Resolved path contract

Before `kawi:plugin@0.16.0`, buffer paths were the display strings stored when
the buffer was opened. They could be relative or shortened, so CLI opens such
as `kawi src/main.rs` could not be mapped into the repository by a plugin.
`$WORKSPACE` is the repository root, not the launch working directory, and the
plugin contract has no working-directory value.

The `kawi:plugin@0.16.0` contract adds a resolved absolute path to buffer
state and listings. It follows these rules:

- Resolve relative input against the working directory Kawi used to open the
  buffer.
- Follow filesystem symlinks and normalize `.` and `..`. For an existing file,
  resolve the full path. For a missing file, resolve its existing parent and
  append the file name. Resolve again after a save creates a file.
- Leave the display path and autocmd matching unchanged.
- Return no value for buffers without a file path or paths whose existing
  parent cannot be resolved. Resolve the workspace root the same way so
  containment compares matching forms.

Git gutter uses only this resolved path for workspace containment and Git
paths. It never joins the display path to `$WORKSPACE`.

## Decoration groups and signs

The manifest declares four groups, and `editor-signs.set` formats use those
group IDs:

| Group | Id | Color | Glyphs |
| --- | --- | --- | --- |
| Added | `added` | `success` | `┃` |
| Changed | `changed` | `info` | `┃`, `~` for changed and deleted |
| Deleted | `deleted` | `error` | `▔`, `▁` |
| Untracked | `untracked` | `success` | `┆` |

The glyphs and rows match built-in `GitSign` rendering, but the colors follow
decoration group semantics. The host maps `success` to its Git addition color
and `info` to its diagnostic information color, not necessarily the built-in
Git change color. Themes can override the groups. Pixel-identical colors are
not part of the contract.

All signs belong to the `signs` scope. Highlights and virtual text are never
supplied, so an update replaces signs without touching other decoration
kinds.

## Repository scope

Every refresh starts by asking Git for four values from the workspace root:

```text
git --no-optional-locks --literal-pathspecs rev-parse \
  --show-toplevel --show-prefix --absolute-git-dir --git-common-dir
```

The command runs with cwd `$WORKSPACE`, null stdin, and inherited environment
plus explicit `LC_ALL=C`, `LANG=C`, `GIT_OPTIONAL_LOCKS=0`,
`GIT_TERMINAL_PROMPT=0`, and `GIT_NO_LAZY_FETCH=1` entries. The process
capability allows only `git`, so the plugin never invokes a shell. Global
`--no-optional-locks` keeps read-only inspection from refreshing the index,
and `--literal-pathspecs` makes later path arguments literal data rather than
patterns. `GIT_NO_LAZY_FETCH=1` makes a missing object in a partial clone fail
instead of starting a network fetch; the process sandbox does not restrict
network access.

The reply must contain exactly four LF-terminated records: repository root,
prefix, absolute Git directory, and common Git directory. The prefix must be
empty, which means `$WORKSPACE` is the repository root. A nested workspace, a
subdirectory passed as a workspace, or a directory inside another repository
has a non-empty prefix and is rejected.

The root must be lexically absolute and at most `MAX_PATH_BYTES`. The absolute
Git directory must be normalized and strictly below the root. The common
directory may be relative to cwd, in which case it is resolved from the root,
or absolute. It must also normalize strictly below the root. Checking the
common directory rejects a linked worktree whose per-worktree Git directory is
inside the workspace while its shared object and ref data live outside. A
linked worktree with its Git directory outside the root is already rejected.
A submodule workspace has a Git directory above it and is rejected; a submodule
inside the workspace appears as a gitlink index entry and has no supported
blob.

These checks bound what Git is asked to inspect, but they are lexical. The
process sandbox is the enforcement boundary. On Linux, the process sandbox
grants read-only runtime paths and `$WORKSPACE`, so repository data has to stay
inside `$WORKSPACE`. macOS does not enforce the same process filesystem scope.
The plan relies on repository-local behavior and does not depend on user or
global Git configuration being readable or writable.

`rev-parse -z` is not supported: Git prints the literal output `-z`. Root
metadata is therefore LF-delimited, and a root containing LF produces extra
records and is rejected. Tab and LF characters in file names are still
supported later through NUL-delimited `ls-files` output.

Root discovery is not cached. Each refresh repeats it so a removed, replaced,
or redirected `.git` cannot outlive validation. The extra process per refresh
is the cost of keeping scope checks independent of earlier state.

## Paths

The active buffer path comes from the resolved path field of
`get-state(false)`, not the display `path`. It must be lexically absolute under
POSIX rules. A missing, relative, or overlong resolved path is ineligible and
clears signs.

Normalization is lexical: it collapses repeated separators, removes `.`
components, resolves `..`, requires the result to stay strictly under the
root, and produces a root-relative path for Git. Backslashes are ordinary
filename characters. The host resolves symlinks before supplying the path.
A symlinked path that resolves inside the workspace shares the root's resolved
form and produces signs; one that resolves outside the workspace stays outside
and clears them.

The expected relative path must be non-empty and use `/` separators for Git.
It is compared as raw text with the path Git prints, not through glob or path
prefix matching. NUL and U+FFFD are rejected in the state path and in Git path
output. NUL cannot appear in a Git output record, and process stdout conversion
is lossy, so U+FFFD cannot be distinguished from an undecodable filename.

A directory buffer is not identifiable from `BufferInfo`: the host sets
`path` and reports `has_file` as true for directory buffers too. A buffer
path pointing at a directory is rejected by the exact record comparison below.
Git lists descendant paths for a directory query, such as `src/main.rs`, which
never equal the expected path `src`.

## Index lookup and blob loading

After repository and path validation, the plugin asks whether the relative
path has a stage-zero index entry:

```text
git --no-optional-locks --literal-pathspecs ls-files -s -z --full-name \
  -- <relative-path>
```

Output records are `<mode> <hash> <stage>\t<path>\0`. The reply must contain
exactly one NUL-terminated record whose path equals the expected relative
path, whose mode is `100644` or `100755`, whose stage is `0`, and whose hash is
40 or 64 lowercase hexadecimal characters. Multiple records mean the path
matched descendants or unmerged stages and are rejected. Other modes cover
symlinks and gitlinks and receive no signs.

A failed index lookup is a refresh failure and never falls through to the
untracked lookup. Only a successful reply with no records moves to the
untracked check:

```text
git --no-optional-locks --literal-pathspecs ls-files --others \
  --exclude-standard --full-name -z -- <relative-path>
```

Exactly one NUL-terminated record equal to the expected path means the buffer
is untracked. No output means ignored or absent and clears signs. A path
mismatch or multiple records also clears signs. Untracked files have an empty
baseline, and every logical buffer line gets an untracked sign.

For a tracked file, the blob size is read before the blob itself:

```text
git --no-optional-locks cat-file -s <hash>
git --no-optional-locks cat-file blob <hash>
```

The size reply must be decimal digits followed by LF and no larger than
`MAX_TEXT_BYTES`. Checking size first avoids transferring an oversized blob.
The blob command then returns the exact index content; no working-tree filters
are applied.

The plugin keeps one validated baseline cache entry keyed by blob hash. After
`ls-files -s` returns a tracked hash, a matching entry skips both `cat-file`
commands and supplies the stored lines directly. A miss reads the size and
blob, applies the limits and checks below, and replaces the entry only after
they pass. An empty blob is a valid entry. Untracked files do not use the
cache. A full tracked cache miss uses four Git processes, a hit uses two, and
an untracked lookup uses three.

`cat-file blob` reaches the guest as a WIT string through lossy UTF-8
conversion. A baseline containing U+FFFD is rejected, so a file with invalid
UTF-8 or a literal replacement character shows no signs instead of running a
diff against altered bytes. A NUL in the baseline or buffer marks binary
content and clears signs. Other control characters are ordinary text.

## Line semantics and diffing

The plugin must match how built-in Git signs interpret the buffer and blob.
Baseline lines follow `kawi-git` line splitting: an empty blob has no lines,
LF ends a line, one trailing CR is removed from every LF-separated segment
including the final segment without LF, and the final LF does not create
another line. A blob containing one LF therefore has one empty line. A literal
final line without LF is included.

Buffer lines follow `Buffer::text_lines()` followed by normalization. That
splitter removes an LF or CRLF line ending, leaves a lone CR alone, and the
normalizer collapses a single empty line to no lines. Final-newline-only
differences do not change the line array and produce no signs. The two rules
are intentionally kept separate: the blob `"\n"` has one empty line, while a
blank buffer with a final newline has no logical lines.

Equal inputs produce no signs. Empty baselines and buffers with no logical
lines produce no signs. Deleting every line of a non-empty buffer produces no
sign because there is no row to mark.

The diff uses `similar`'s Myers algorithm, the same differ as built-in Git
signs. `similar` trims common prefix and suffix lines, interns distinct lines
for large inputs, and releases its working arrays after use. The returned
operations are grouped into hunks at runs of equal lines; adjacent insert and
delete operations in one run form a change. Repeated-line ambiguity can choose
different but equally short hunks from `similar`, so tests assert sign geometry
for the chosen hunk rather than identical internal grouping.

Each diff has a `MAX_DIFF_TIME` deadline. `similar` checks the deadline during
its Myers search and returns a coarse delete-and-insert diff when it expires
instead of failing. Prefix and suffix scans and line interning are not
deadline-checked, so the input caps bound that work. The plugin checks the same
deadline after the diff returns and discards any result at or past it, so an
expired coarse diff is never published. The bounded case uses memory
proportional to input lines and at most `MAX_SIGN_COUNT` output signs.

## Sign mapping

Each hunk uses the same rows and kinds as built-in Git signs:

- An insertion marks the added rows as added.
- A deletion marks the row before the insertion point as deleted, or row 0 as
  top-deleted when the insertion point is at the start.
- A change marks `min(added, removed)` rows starting at the insertion point.
  If more lines were removed than added, the final marked row is changed and
  deleted instead of changed.
- Extra added rows after those changed rows are marked added.
- Untracked files mark every buffer line as untracked without diffing.

Rows outside the buffer line count are skipped. When a later hunk marks a row
already marked by an earlier hunk, the later sign replaces it, matching
built-in overlay order. Zero-line buffers produce no signs even when the blob
is non-empty.

The mapper builds one sign per row, so duplicate overwrites leave no duplicate
rows in the published list. More than `MAX_SIGN_COUNT` resulting signs fails
the refresh rather than truncating decorations.

## Refresh lifecycle

`init` registers autocmds for `buffer_changed`, `file_saved`, `buffer_enter`,
and `buffer_closed` with no pattern, buffer, or once restrictions, then
requests an immediate timer. A registration failure returns an error; the
host owns partial cleanup. The guest keeps only plain data between callbacks:
the tracked active buffer id, the pending timer id, and at most one cached
baseline keyed by blob hash.

Callbacks do bookkeeping, timer scheduling, and cancellation, never blocking
Git work or full-text reads. Timer callbacks start a refresh; background job
callbacks advance it. This keeps event delivery short and lets debounce
coalesce edits while an earlier refresh is still pending.

| Event or timer | Active buffer state | Action |
| --- | --- | --- |
| `init` | unknown | Schedule 0 ms initial refresh |
| `buffer_enter` | set to event buffer | Replace timer with 0 ms refresh |
| `buffer_changed` for active buffer | unchanged | Replace timer with 150 ms refresh |
| `file_saved` for active buffer | unchanged | Replace timer with 0 ms refresh |
| `buffer_changed` or `file_saved` while active is unknown | unchanged | Replace timer with 0 ms refresh |
| `buffer_closed` for active buffer | clear | Cancel timer and active run for the buffer, no decoration call |
| Other event for a different or unknown buffer | unchanged | Ignore |
| Timer with an old id | unchanged | Ignore |
| Timer with the pending id | set to captured buffer after state read | Clear pending id and start refresh |
| `process_job` for the active run | unchanged | Drain and advance the refresh |
| `process_job` for a stale job | unchanged | Ignore |

A refresh records the captured buffer as active once its state read succeeds,
before any Git work. This covers startup, where the host sends no initial
`buffer_enter`; without it, edits and saves would be ignored as events for an
unknown buffer. A failed state read leaves the tracked buffer unchanged. An
edit or save while active is unknown schedules an immediate refresh, so a
failed first read does not disable the plugin until the next buffer switch.

There is at most one pending timer and at most one active run. Scheduling a
refresh cancels the previous timer and kills the active job. A cancel or
schedule failure is returned to the host; no signs are changed. A timer that
already fired can still deliver a callback after cancellation, so identity is
checked by id. The 150 ms delay matches the editor's built-in sync debounce
and is not a configurable plugin setting.

A refresh runs as a state machine across callbacks:

1. The timer callback reads state with `get-state(false)` and captures buffer,
   revision, and resolved path. On success, record that buffer as active.
   Failure before a revision is captured leaves signs and the tracked buffer
   unchanged. Validate the resolved path and start the repository discovery
   job through `open-background`.
2. Each `process_job` callback for the active run drains output and advances
   one step: classify the path through `ls-files`, resolve a tracked baseline
   from the cache or Git (`rev-parse`, index lookup, blob size, blob), or mark
   an untracked file. Each successful step starts the next background job.
3. When the baseline is ready, read full text with `get-state(true)`. Its
   buffer, revision, and resolved path must equal the captured state. Split
   lines, check limits, diff, map signs, and publish the complete sign list at
   the captured revision.

A mismatch between the two state reads is stale and discarded without
mutation. A stale `editor-signs.set` reply is also discarded. The queued
`buffer_changed` event or the next save or entry schedules a fresh refresh and
cancels the active run; the plugin does not retry old signs or run a retry
loop.

Only the active buffer is refreshed. Leaving a buffer does not clear its
signs. The host rebases them across edits, and closing a buffer or stopping
the plugin removes them. Re-entering a buffer schedules an immediate refresh,
so a retained link or copied buffer is corrected at entry. Events for inactive
buffers are ignored because the plugin tracks identity from event payloads and
does not read inactive buffers.

## Git job execution

Each Git command is one background job, and only one job runs at a time. The
plugin opens it through `open-background`, then drains it from `process_job`
callbacks. A drain returns queued stdout and stderr chunks and the terminal
status once the process has exited. Stdout is accumulated only up to its
purpose-specific cap; stderr is discarded so it cannot fill the host queue. If
stdout output is still arriving when an exit is observed, the terminal event
is only delivered after the queue drains, so treating a missing status as
pending protects queued output.

A command must exit successfully for its stdout to be used. Nonzero exits are
terminal failures and clear signs. If output exceeds its cap or validation
rejects it early, the plugin kills the job. A kill that reports the job closed
or not found is accepted because the process may have exited first. Host
timeout and plugin stop also clean up jobs.

`process_jobs` validates the command allowlist, cwd, argument count, argument
bytes, and environment size before spawning. The guest checks path and argument
limits first so malformed or oversized input is not sent to a job, then caps
stdout while draining it.

The plugin sets `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_CONFIG_NOSYSTEM=1` so
sandboxed Git does not read the host user's or system configuration files.
Environment entries can only add or override inherited variables. The guest
cannot remove inherited `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, or
similar variables. Repository and path validation still bound where Git
inspects, and the Linux sandbox bounds filesystem access. On macOS the child
has the user's filesystem access, so inherited Git variables can direct it
outside the workspace; installing a plugin that spawns `git` relies on the
user trusting that executable and its environment. A hostile or unusual
inherited Git environment can always make a refresh fail and clear signs.

Background callbacks keep timers and autocmd delivery responsive while a Git
command runs. Scheduling a new refresh or closing the active buffer kills the
active job, and revision checks keep any late result from being published. The
host owns timeout and stop cleanup.

## Failure rules

A refresh has three outcomes:

- Publish the complete signs at the captured revision when still current.
- Clear signs at the captured revision for a current failed or ineligible
  refresh.
- Leave decorations untouched when the result is stale, a capability is
  denied, or state could not be captured.

After a revision is captured, every non-denial failure clears that buffer's
active signs: missing or invalid resolved path, repository outside scope,
ignored or absent file, malformed output, nonzero Git exit, oversized text or
output, binary baseline, rejected encoding, diff deadline expiry, and host
read or job-open errors. A partial sign list is never published. Clearing uses
an empty list at the same captured revision, so a stale clear cannot affect a
newer edit.

`CAPABILITY_DENIED` always leaves decorations untouched, including denial from
`process_jobs`, `get-state`, or `editor-signs.set`. A state read failure before
a revision is captured cannot safely clear signs and also leaves them
untouched. A failed sign write has nothing further to mutate.

Expected refresh failures are handled in-band and let the timer or
`process_job` callback return success. They are not logged, displayed, or
retried. The next event or timer starts a fresh refresh. Only failures to
replace or schedule a refresh timer are returned to the host from an event
callback.

## Limits

| Constant | Value | Purpose |
| --- | --- | --- |
| `MAX_TEXT_BYTES` | 4 MiB | Cap baseline and buffer text independently |
| `MAX_LINE_COUNT` | 50,000 | Cap baseline lines and buffer lines independently |
| `MAX_SIGN_COUNT` | 4,000 | Stay below the host's 10,000-decoration limit |
| `MAX_DIFF_TIME` | 100 ms | Bound each Myers search below the 150 ms debounce |
| `MAX_PATH_BYTES` | 32 KiB | Bound state and Git paths before spawning |
| `MAX_METADATA_BYTES` | 256 KiB | Bound `rev-parse`, `ls-files`, and size stdout |
| `MAX_CAT_FILE_SIZE_BYTES` | 32 bytes | Bound the decimal blob-size reply |

The single baseline cache entry is bounded by `MAX_TEXT_BYTES` and
`MAX_LINE_COUNT` and stays in guest memory. The host job output limit is 8 MiB,
and job event queues can apply backpressure at 1024 items or slightly over
8 MiB of queued bytes. Metadata, size, and blob outputs have smaller caps here
and are drained continuously. Buffer state reads are limited by the host's
16 MiB full-state response before guest processing; the guest's 4 MiB text cap
rejects the response immediately afterward. The host copies and serializes the
full buffer on its main loop before replying, so keys that arrive during a
large state read wait for that work; the gate workload covers that overlap.
The transient allocation is bounded, and the memory gate measures the actual
peak.

The manifest sets `timeout_ms = 5000`. The guest reads the monotonic clock to
enforce `MAX_DIFF_TIME`; job deadlines remain host-owned.

## Module layout

The crate keeps pure parsing, diffing, and planning separate from host calls:

- `lib.rs`: lifecycle exports, autocmd registration, callback dispatch into
  timer bookkeeping and active-run cancellation.
- `state.rs`: active buffer and pending timer state, plus pure transitions and
  stale-id checks.
- `refresh.rs`: pure refresh state machine and command action selection.
- `driver.rs`: the only refresh coordinator: active run, state snapshots,
  background job advance, sign writes, cancellation, and outcome selection.
- `git/mod.rs`: Git module declarations.
- `git/command.rs`: command specifications, read-only plumbing, and bounded
  environment overlays.
- `git/process.rs`: the only `process_jobs` client: background open, drain,
  bounded stdout, and kill.
- `git/parse.rs`: pure parsers for repository metadata, index records,
  untracked records, and blob size.
- `baseline.rs`: single-entry cache of validated baseline lines keyed by blob
  hash, with pure lookup and replacement transitions.
- `path.rs`: lexical absolute POSIX path classification, normalization,
  containment, and relative path formatting.
- `limits.rs`: named caps and debounce duration.
- `diff.rs`: logical line splitting, `similar` Myers diff with deadline
  handling, and hunk grouping.
- `signs.rs`: hunk-to-sign mapping, glyph and group selection, overwrite order,
  and sign-count enforcement.

Pure modules take data and return outcomes without WIT calls. Host interfaces
are driven only from lifecycle hooks in `lib.rs`, refresh work in `driver.rs`,
and process work in `git/process.rs`. No production trait layer is added only
for testing. Modules stay below 300 lines; splitting a pure module follows its
data boundary rather than convenience.

## Test harness and coverage

Pure tests use small tables and fixtures without a running editor:

- POSIX path classification and normalization: literal backslashes, dot
  segments, root equality, prefix boundaries, relative paths, NUL, U+FFFD, and
  the path byte cap.
- Metadata parsing: four exact records, non-empty prefix, Git directory or
  common directory outside the root, relative common directory, embedded LF,
  missing final LF, malformed paths, and rejected encodings.
- Index and untracked parsing: regular and executable modes, 40- and 64-digit
  hashes, stage zero, duplicate records, descendant paths, exact directory
  paths, newline and tab file names, NUL framing, ignored or empty output, and
  a failed index lookup that must not become an untracked lookup.
- Baseline cache: an empty blob is a valid hit, the same hash returns stored
  lines, and a different hash replaces the entry.
- Blob size parsing: decimal digits, trailing LF requirement, oversized values,
  and malformed replies.
- Line splitting parity fixtures: empty input, one LF, consecutive LFs, CRLF,
  lone CR, missing final LF, blank buffer normalization, and embedded NUL.
- Myers diff and hunk grouping: insert, delete, change, mixed runs, common
  prefix and suffix, repeated lines checked by sign geometry, no hunk for a
  final-newline-only edit, deadline expiry, and line caps.
- Sign mapping: added rows, delete before a row, top delete at row 0, change
  shorter than deletion producing changed-and-deleted, extra additions, zero
  line buffers, duplicate-row overwrite order, untracked lines, and the sign
  cap.
- Timer and active-buffer transitions: initial scheduling, adopting the
  buffer from a successful refresh, unknown-state recovery on edits and saves,
  replacement, stale ids, inactive events, active close, and no decoration
  calls from event callbacks.

App-backed tests build the plugin and run it against temporary Git
repositories:

- Tracked unstaged edits produce expected signs after debounce, including
  unsaved edits. Saves schedule an immediate refresh.
- A file open at startup gets signs from the initial refresh, and later edits
  and saves refresh without a `buffer_enter` event.
- After a failed first state read, the next edit adopts the active buffer and
  produces signs.
- Staged-only changes show no signs; staged plus unstaged compares with the
  index, not with unstaged HEAD.
- Untracked and non-ignored files show untracked signs; ignored files clear.
- A buffer switch keeps departing signs, refreshes the entered buffer, and a
  closed buffer loses its signs.
- A relative display path with a resolved absolute path produces signs; a
  missing or relative resolved path clears them.
- A symlinked directory resolving inside the workspace produces signs, while
  a symlinked path resolving outside the workspace clears them.
- Nested workspaces, non-repositories, linked worktrees with the common
  directory outside the root, directory buffers, binary files, and invalid
  UTF-8 baselines clear signs.
- A second refresh of the same tracked blob hash starts no `cat-file` jobs;
  changing the index hash loads the new blob.
- A failed blob load clears signs and leaves the previous cache entry intact;
  an untracked refresh still starts three Git jobs.
- Delayed Git output from an older revision is discarded and cannot overwrite
  a newer refresh.
- A denied capability leaves existing decorations untouched. Non-denial Git
  and host failures clear at the captured revision when it is still current.
- Stopping, restarting, or disabling the plugin removes timers and signs, and
  no job remains after timeout or stop.

Test names are sentences stating one behavior. Each test makes one claim and
uses the smallest fixture that distinguishes it.

### Gate workload

The release-only gate applies the forcing-wave keypress and memory limits to
the actual built plugin in release Kawi. It sets `git_signs = false` in both
the plugin and baseline configurations and compares each workload with and
without the plugin:

- Keypress-to-visible-commit latency for at least 1,000 scripted keys typed
  through the real terminal loop at deterministic pacing that mixes rapid
  20-40 ms keys with pauses longer than the 150 ms debounce, so debounced
  refreshes run during the timed key sequence.
- Keypress-to-visible-commit latency for at least 1,000 keys sent while a
  refresh is in flight, including a tracked buffer near `MAX_TEXT_BYTES` whose
  edit starts a refresh. The host copies and serializes the full buffer on its
  main loop during that refresh, and the samples include keys that arrive
  during the copy. The harness confirms from signs and job activity that a
  refresh overlapped the timed keys.
- Peak guest linear memory, including the cached baseline and job output
  buffers, plus host-side job, event, and decoration storage for the plugin,
  compared with the combined 64 MB budget.

Plugin-added p99 keypress-to-visible-commit latency must stay under 5 ms, and
combined guest and host peak memory must stay under 64 MB. The gate runs three
times and records the worst result. Limits are absolute; a baseline result
never relaxes them. Timing assertions stay out of ordinary tests.

### Verified gate results

Recorded on 2026-12-30 at commit `36f39a50` on the
[forcing-wave test machine](plugin-forcing-wave.md#test-machine-and-files),
with normal desktop processes running. The harness ran three times with 1,000
samples per workload and run:

```sh
cargo test --release -p kawi --test fuzzy_gate git_gutter_gate_meets_forcing_wave_limits -- --ignored --nocapture --test-threads=1
```

All limits passed on the worst run. Worst values are selected independently
per metric, so a plugin reference and its baseline reference can come from
different runs.

| Metric | Worst of 3 | Limit |
| --- | ---: | ---: |
| Editing plugin p99 | 5.066 ms | reference |
| Editing baseline p99 | 4.656 ms | reference |
| Added editing p99 | 0.653 ms | <= 5 ms |
| In-flight plugin p99 | 5.816 ms | reference |
| In-flight baseline p99 | 5.139 ms | reference |
| Added in-flight p99 | 0.950 ms | <= 5 ms |
| Peak plugin memory | 19.90 MiB (20,862,332 bytes) | < 64 MiB |

The peak memory total was 13,172,736 guest bytes, 4,183,708 job bytes,
3,505,888 event bytes, and 0 overlay bytes. During the in-flight workload, the
first navigation keys arrived at 5 ms intervals, so a key was committed while
the host copied the near-limit buffer, and a timed key stalled past 5 ms before
the visible git-gutter sign appeared.

## Contract findings to carry forward

- The forcing-wave capability row omits `editor.buffers`, which is required to
  receive `buffer_enter` events.
- `BufferInfo` reports directory buffers as having a file path, so the guest
  cannot reject them before starting Git work. An explicit buffer kind or
  directory flag would avoid the process calls and make the boundary clear.
- Process stdout is converted to a WIT string with lossy UTF-8 handling. The
  plugin cannot distinguish invalid bytes from a literal U+FFFD, so it rejects
  that character in baseline text and Git paths. Raw bytes or an encoding
  status would remove the false rejection.
- Process environments can only add or override inherited variables, never
  remove them. Inherited `GIT_*` variables cannot be cleared for a clean
  read-only Git environment.
- The host exposes no repository or index change event. Signs become stale
  after external staging, reset, or commit until another supported event or
  restart. Polling the index to compensate would add background work for every
  open buffer.
- Repository discovery has no NUL-delimited output mode. Roots containing LF
  cannot be parsed safely and are rejected.
- Host size-limit errors use the generic internal RPC error rather than a
  distinct response-too-large code. The failure policy does not depend on
  distinguishing them, but diagnostics cannot tell them apart.

## Implementation order

1. Land the resolved-path and background-job contract additions in
   `kawi:plugin@0.16.0`.
2. Implement pure path, parser, line-splitting, diff, sign, limit, and state
   modules with tests.
3. Implement the background refresh state machine and app integration.
4. Complete app-backed repository, stale-result, failure, cleanup, latency,
   and memory coverage.
5. Run repository formatting, Clippy, and tests before splitting the work into
   focused commits.
