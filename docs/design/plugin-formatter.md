# Formatter plugin plan

Status: Proposed, 2027-01-01, for R4 in
`docs/design/rust-sdk-roadmap.md`. No implementation exists yet. The plan uses
only `kawi:plugin@0.16.0`. If a requirement needs another host function, WIT
type, or lifecycle change, implementation stops and the gap becomes a separate
architecture proposal.

## Outcome

The formatter stress plugin formats the active Rust buffer with `rustfmt`. It
is `examples/plugins/formatter`, an independent crate outside the root
workspace, built against the SDK. Its manifest name is `formatter`. Manual
formatting uses a plugin command, and optional formatting after save uses the
`file_saved` event. A successful format replaces only changed line ranges in
one edit. Failures leave the buffer unchanged and report a bounded message.

The plugin is deliberately small. It has one formatter, one input path, one
configuration scope, and no registry. The useful behavior is a complete
external formatter loop: snapshot, process job, streamed output, minimal diff,
stale handling, cancellation, timeout, undo, and failure reporting.

## Reference behavior

The design follows the working parts of established Neovim formatter plugins:

- `conform.nvim` runs stdin formatters on buffer text and file formatters on a
  temporary file in the same directory, chooses a formatter by filetype, and
  applies minimal edits from an LSP-style edit list so marks and folds survive.
  Its synchronous `format_on_save` runs before the write. Its asynchronous
  `format_after_save` runs after the write and saves again.
  [Repository](https://github.com/stevearc/conform.nvim)
  [Minimal edits](https://github.com/stevearc/conform.nvim/blob/master/doc/advanced_topics.md)
  [Debugging formatters](https://github.com/stevearc/conform.nvim/blob/master/doc/debugging.md)
- `formatter.nvim` treats formatter execution as asynchronous work, supports
  stdin and temporary-file input, conditions, timeouts, and before and after
  hooks, and keeps each formatter configuration opt-in.
  [Repository](https://github.com/mhartington/formatter.nvim)
- The `none-ls.nvim` formatting-on-save guidance documents the central trap:
  synchronous before-save formatting writes once and is predictable, while
  asynchronous after-save formatting writes twice and needs careful save
  coordination.
  [Guidance](https://github.com/nvimtools/none-ls.nvim/wiki/Formatting-on-save)

Kawi plugins cannot run before a save. `file_saved` fires after the disk write,
so this plugin exposes `format_after_save`, not `format_on_save`. It follows
the conform model: after a successful format, it saves once more. The built-in
Kawi formatter already supports synchronous format-on-save and remains the
right tool when one write matters.

## Decisions for review

These scope limits are proposed, not approved:

- Use `rustfmt` only. Do not add a formatter registry, user-supplied commands,
  user-supplied arguments, LSP fallback, range formatting, injected languages,
  or temporary-file mode.
- Run `rustfmt` with buffer text on stdin and formatted text on stdout. Kawi's
  process stdin cap is 1 MiB, so larger buffers are refused before a job
  starts. A temporary-file path would need `fs.write`, plugin data cleanup, and
  a read-back, which is not part of R4.
- Expose `format_after_save` with default `false`. When it succeeds, save once
  to persist the formatted text. Do not claim pre-save semantics.
- Format only active, file-backed Rust buffers whose resolved path is inside
  `$WORKSPACE`. Unsaved scratch buffers and files outside the workspace are
  refused with a message. Automatic save formatting ignores them silently.
- Report failures with `ui.message`. Do not parse rustfmt diagnostics or
  publish editor diagnostics in this slice.
- Declare no default keymap. The built-in formatter already owns the usual
  format keymap, and the plugin command is explicit.

## Capabilities

The manifest declares only:

| Capability | Declaration | Use |
| --- | --- | --- |
| `editor.autocmds` | `true` | Subscribe to buffer, save, close, and enter events |
| `editor.commands` | `true` | Register `formatter.format-buffer` |
| `editor.schedule` | `true` | Schedule and cancel the process deadline timer |
| `editor.read` | `true` | Snapshot active state and buffer text |
| `editor.write` | `true` | Apply one minimal edit |
| `editor.buffers` | `true` | Receive `buffer_enter` events |
| `editor.execute` | `commands = ["file.save"]` | Save once after an after-save format |
| `process.spawn` | `commands = ["rustfmt"]` | Run the formatter and its background jobs |
| `fs.read` | `paths = ["$WORKSPACE"]` | Let rustfmt read workspace configuration |
| `ui.message` | `true` | Report failures and ignored manual commands |

It declares no `editor.decorations`, `ui.prompt`, `fs.write`, or `net.connect`.
The command callback opens the job and returns; process output arrives through
`ProcessJob` callbacks. A held command waiting on process output would delay
buffer edits and saves that must cancel it.

## Settings and command

The manifest declares three settings:

| Setting | Type | Default | Bounds |
| --- | --- | --- | --- |
| `format_after_save` | boolean | `false` | none |
| `edition` | string enum | `2021` | `2015`, `2018`, `2021`, `2024` |
| `timeout_ms` | integer | `1000` | `100` to `4000` |

`timeout_ms` stays below the manifest's 5000 ms invocation budget. The host
validates settings from `plugins.toml`; the plugin uses the values returned by
the configuration interface and does not validate them again. A request
captures the settings it started with, so an in-flight run keeps its edition,
deadline, and after-save intent. The command `formatter.format-buffer` formats
the active buffer on demand. There is no default keymap. The command returns
an empty success after scheduling work.

`rustfmt` arguments are fixed by the plugin:

```text
rustfmt --emit stdout --edition <edition> --quiet
```

There is no arbitrary argument setting. A user cannot turn the allowlisted
`rustfmt` command into an arbitrary file writer through plugin settings. The
cwd is `$WORKSPACE`. This resolves workspace-level `rustfmt.toml` only; nested
configuration directories are outside this slice.

## Eligible buffers

A buffer is eligible when all of these hold:

- It is the active buffer.
- Its language is `rust`.
- Its resolved path is an absolute path inside the resolved `$WORKSPACE`.
- Its text is available through the active state snapshot.
- Its UTF-8 text is at most 1 MiB.

Use the resolved-path containment rule established by Git gutter. Do not join
the display path to `$WORKSPACE`. Do not introduce a shared example-plugin
library for one small helper. Manual formatting of an ineligible buffer sends
one message. An automatic trigger ignores an ineligible buffer.

An ineligible state includes a scratch buffer with no path, a relative or
unresolved path, a file outside the workspace, a non-Rust file, a closed
buffer, and a buffer larger than the host input cap. These are boundary checks,
not defensive copies of host guarantees.

## Format lifecycle

The plugin keeps at most one active format session:

1. A command or save event captures the buffer id, revision, path, and exact
   text when eligible.
2. A new request cancels the active job and deadline before starting. This
   applies to a repeated command and a newer save.
3. The plugin starts the deadline timer, then opens a background job with
   `stdin` set to `pipe`, cwd `$WORKSPACE`, and the fixed argument list. A
   timer cancel follows a spawn denial or failure.
4. The plugin writes the snapshot to stdin in one call, then closes stdin.
   Input is already capped at the 1 MiB write limit. A write failure is
   retained and classified after the job exits, because a formatter that
   rejects input often closes stdin early and reports the useful error on
   stderr.
5. `ProcessJob` callbacks drain available output. Combined job output is
   capped by the host at 8 MiB, and a truncated output event ends the session
   as an output-limit failure after killing the job. The plugin keeps at most
   1 KiB of stderr for the failure message. The callback never waits for
   terminal status.
6. When the drained status is terminal, exit code zero with a successful
   write, no truncation, and output within limits is a successful format.
   Nonzero exit, a killed process, a failed process state, an output overrun,
   or a write failure is a formatting failure.
7. On success, verify the active buffer is still the same buffer at the same
   revision, compute the minimal edit from the snapshot to stdout, and apply
   it. If there are no changes, finish without an edit or another save.
8. On an apply conflict for a manual command, discard the formatter output
   and rerun from a fresh snapshot at most twice. Never rebase output computed
   for older text. If the attempts are exhausted, finish without an edit and
   explain that the buffer changed. An after-save format never retries a
   conflict: it drops the result instead of formatting and saving newer text
   that the user has not saved.

A buffer change, close, or active-buffer switch cancels an active job and its
timer. Kawi does not deliver the plugin's own edit as `buffer_changed`, so
applying a format does not cancel itself. Cancellation by other changes is
silent because user input caused it. A result arriving after cancellation is
ignored by job id and session generation. The command does not apply text
after the snapshot revision differs from the active revision, even when a
cancellation event has not yet been delivered.

Process output is drained through the background job interface, not an async
`open` future held by the command. This keeps command completion independent
of rustfmt runtime and lets edit and save callbacks drive cancellation. It also
reuses the job pattern already proven by Git gutter. Fuzzy finder remains the
example that covers the async stream and future interface.

## Timeout, cancellation, and cleanup

The deadline covers opening, input transfer, and output collection. A fired
deadline kills the job, ends the session, and reports `rustfmt timed out after
<N> ms` for a manual request and for an after-save request. A user edit or
newer request cancels the deadline instead of reporting a timeout.

Cleanup is idempotent:

- Cancel the deadline timer before killing the job.
- Clear the session before issuing kill or drain calls that can re-enter.
- Treat an already closed job during cancellation as already finished.
- Ignore late output and status callbacks whose job id is no longer current.
- Drop collected text with the session.
- Let host stop, restart, disable, and reload remove timers and kill jobs. The
  plugin does not persist jobs or data.

A synchronous job write may block while a formatter refuses to read stdin. The
host invocation budget remains the outer bound. The plugin deadline starts
before the write so it can kill a job as soon as control returns to a
callback. If a blocked write can consume the entire invocation budget or trap
before the deadline runs, record the finding; do not add a process-specific
host workaround.

## Minimal edit mapping

A formatter returns the whole file, but the plugin must not replace the whole
buffer when one line changed. Compute a line diff between the snapshot text
and formatted stdout using `similar`, already used by Git gutter. The plan
keeps exact bytes on both sides:

- Split text into lines while retaining line terminator information, so a
  final newline and a missing final newline are distinct.
- Group adjacent changed lines into non-overlapping hunks. An insertion is an
  empty range in the original text; a deletion is a replacement with empty
  text.
- Convert each hunk to a Kawi edit at line boundaries. Columns are UTF-8 byte
  counts, never character counts or display columns. Most boundaries are at
  column zero; a replacement at the end of a line without a newline uses the
  line's byte length.
- Send every hunk in one `editor.write` apply call. An empty hunk list sends
  no call. Hunks must be non-overlapping and use positions in the snapshot
  revision; the host accepts them in any order.
- If stdout equals the snapshot, return success with no edit and no message.

The plugin uses the public apply call with the snapshot revision instead of
the SDK retry helper. The helper rebuilds edits synchronously after a
conflict, but rebuilding formatted output requires another process run. The
bounded rerun loop belongs in the plugin. The helper remains unchanged.

One apply call makes all formatted ranges one undo step. The plugin does not
save, format, or alter other buffers. It does not promise cursor, fold, or mark
positions beyond what the host's minimal edit application preserves.

## After-save behavior

When `format_after_save` is true and an eligible active buffer emits
`file_saved`, start a format session. A successful edit marks the buffer dirty
through the normal edit event, then the plugin calls the allowlisted
`file.save` built-in command once. On failure, the formatted buffer remains
dirty and the failure message explains why the second save did not happen.

The guard is per automatic save, not per revision alone:

- Set a pending automatic-save token before calling `file.save`.
- Consume the token on the next `file_saved` for that buffer and ignore that
  event. It may report a different revision if a built-in save hook changed
  the buffer during the save, and it still must not restart formatting.
- Clear the token if the `file.save` call returns an error or the buffer
  closes before its save event arrives. The host clears plugin state on stop,
  restart, or reload.
- While the token is pending, ignore an automatic trigger for that buffer.
- A later manual save formats again after the token is consumed.

A user save during an active format cancels the old job and starts from the
newly saved snapshot. A manual format during an active format does the same.
An after-save format that produces no changes does not save again and consumes
no token. If the user also enables built-in `format_on_save`, the two settings
can both act on one save. The plugin documents choosing one; it does not
inspect or disable editor settings.

## Failure reporting

Failures use one single-line `ui.message` bounded to the host's 1024 byte
message limit. Control characters are removed, and stderr contributes only its
first non-empty line, truncated on a character boundary. Messages are:

- manual command on an ineligible buffer: which eligibility condition failed
- missing or denied process: rustfmt could not start, or is not permitted
- input over 1 MiB: the buffer exceeds the formatter input limit
- apply denial or failure: the buffer was not changed
- write failure with a zero exit: the input could not be sent
- timeout: formatted with the configured duration
- nonzero exit or signal: exit status and the first useful stderr line
- output limits: rustfmt output exceeded the output limit
- stale edits: the buffer changed while formatting
- after-save save failure: the edit applied but the file was not saved

No formatter failure changes buffer text. Nonzero rustfmt output on stdout is
discarded; only exit code zero makes output eligible. Failures of background
callbacks that happen after an automatic trigger are still shown, because a
silent after-save failure leaves a dirty buffer with no explanation. A failed
`ui.message` call bubbles to the host callback error for plugin-log reporting;
it is not swallowed or allowed to trap.

## Module layout

Keep each file focused and split modules before they approach 300 lines:

- `lib.rs`: lifecycle, registrations, command dispatch, callback dispatch
- `config.rs`: typed settings and the fixed rustfmt invocation
- `state.rs`: active session, generation, deadline, pending save token
- `eligibility.rs`: active buffer checks and resolved-path containment
- `job.rs`: process start, input transfer, output drain, status, cleanup
- `diff.rs`: line splitting, minimal hunks, edit conversion
- `report.rs`: failure selection, cleanup of stderr, bounded messages
- `tests.rs`: unit cases, with submodules if the suite grows

The crate uses `kawi-plugin-sdk` 0.16.0 and `similar` 2 with
`wasm32_web_time`, matching Git gutter. It adds no other dependency. Build
with the same `build.sh` pattern as the other examples and commit the rebuilt
`.wasm` artifact and manifest hash.

## Tests

Unit tests cover pure decisions with short, sentence-style names and one claim
per test:

- line diff finds no hunks for identical text
- a changed middle line produces one replacement hunk
- an insertion produces an empty original range
- a deletion produces empty replacement text
- adding a final newline produces a hunk
- removing a final newline produces a hunk
- an empty buffer maps formatted output to a valid insertion
- an all-changed buffer maps to a valid replacement
- multibyte lines map to UTF-8 byte column positions
- formatter line endings remain byte-exact in edit text
- stderr summaries strip control characters
- stderr summaries respect the message limit
- only an active Rust workspace buffer is eligible
- a scratch buffer is not eligible
- a matching save event consumes the pending automatic-save token
- a failed save call clears the pending automatic-save token
- a stale session never maps output from an older revision

The headless plugin harness pins exact host interactions and failure
boundaries. Each JSON case makes one claim and uses `process.open_background`
job steps rather than a real formatter:

1. A manual command on an active Rust file opens `rustfmt` with the fixed
   arguments, `$WORKSPACE` cwd, and piped stdin.
2. A manual command writes the snapshot to stdin and closes stdin.
3. Formatted output with one changed line sends one apply call containing only
   that line's replacement.
4. Identical output sends no apply call.
5. A nonzero exit keeps the buffer unchanged.
6. A nonzero exit sends one message containing the stderr summary.
7. A spawn denial opens no job.
8. A spawn denial sends one failure message.
9. A write failure followed by a nonzero exit reports the formatter's stderr.
10. Truncated stdout kills the job.
11. Truncated stdout keeps the buffer unchanged.
12. A buffer over 1 MiB is refused before any job opens.
13. A deadline fire kills the job and reports the timeout.
14. A job event arriving after the timeout is ignored.
15. A user edit cancels the job without a message.
16. Output from a cancelled job never reaches the apply call.
17. A manual apply revision conflict reruns from the current text.
18. A third manual apply conflict ends without an edit.
19. A non-Rust buffer opens no job.
20. A scratch buffer opens no job.
21. An out-of-workspace file opens no job.
22. An inactive buffer's save opens no job.
23. `format_after_save` off ignores a save.
24. `format_after_save` on starts one format.
25. A successful after-save format calls `file.save` once.
26. The `file_saved` event from the automatic save starts no second format.
27. A user save after the automatic-save event starts a new format.
28. A failed after-save save leaves the edit in the buffer.
29. A failed after-save save sends one failure message.
30. Denying `editor.write` leaves buffer text unchanged.
31. Denying `file.save` leaves the formatted buffer dirty.
32. Denying `ui.message` makes the callback return the host error.
33. An after-save apply revision conflict drops the result without retrying.
34. A non-denial spawn failure sends one failure message.
35. A write failure with exit zero reports the input failure.

Capability denial cases assert the missing capability and that no later call
in the workflow happens. They do not duplicate host conformance coverage.

Real editor checks use the built plugin and actual `rustfmt`: manual format,
after-save format with one automatic save, undo with one command restoring the
exact pre-format text, parse error leaving text intact, no-rustfmt startup
error, rapid edits cancelling a large format, and timeout and cancel behavior
using a temporary slow `rustfmt` shim first on `PATH`. The shim records whether
it was killed and never replaces the formatter for normal manual verification.

CI adds the existing example sequence for the formatter: `cargo fmt --check`
on the crate, crate tests, `build.sh`, a check that the committed artifact is
current, plugin harness cases, and wasm32-wasip2 clippy. No core test or
capability fixture changes are expected.

## Performance and port gates

Record the budget before measuring, as required by the port probes:

- Plugin-added keypress latency p99 stays within 5 ms while a format job is
  active, measured against the same editor with the plugin disabled.
- Cancelling on a buffer edit, close, switch, or replacement request reaches
  killed process state within 50 ms.
- A 1 MiB Rust buffer completes formatting within the configured deadline in
  the manual gate; with the default 1000 ms setting it either finishes under
  that deadline or reports a timeout. The result applies as one edit.
- Peak plugin memory stays under 64 MiB with a 1 MiB snapshot and 8 MiB output
  cap. Compare old and new allocator peaks with the plugin enabled and
  disabled.
- No job or timer remains after completion, timeout, cancellation, stop, or
  restart. No write or apply follows cancellation.
- Measure host apply time for the gate edit and report it separately from
  plugin work. Apply time does not get folded into the keypress budget.

Use whichever existing forcing-wave latency and memory gates apply, without
relaxing them. Compare process job choreography with Git gutter and fuzzy
finder baselines; this plan introduces no primitive, so there is no new
primitive baseline to add. If the background job write or output drain cannot
meet the timeout and cancellation bounds, stop and record the blocker before
adding a host API.

## Contract findings

Expected findings to verify and log with the next available IDs after the
existing Surround entries:

- Kawi has no pre-save plugin hook, so a plugin formatter can only implement
  after-save formatting and a second write. This is a semantic gap against
  synchronous `format_on_save`, not a bug. Built-in formatting covers the
  pre-save path; defer a host hook unless the port proves it necessary.
- Background job stdin is bounded at 1 MiB and has no temp-file input mode.
  Buffers over the cap cannot use a stdin formatter without a plugin-managed
  file and `fs.write`. Log the boundary; do not add a formatter-specific file
  API.
- `process_jobs.write` is synchronous while job status draining is callback
  driven. Verify whether a formatter that stops reading stdin can delay the
  deadline past the invocation timeout. Report the result instead of assuming
  the timeout always runs while a host call is blocked.
- Process job cwd can be the workspace but not the active buffer's directory.
  Nested `rustfmt.toml` files are ignored. Log this limitation if it affects
  the workflow; passing arbitrary config paths is not in scope.
- The SDK retry helper cannot rebuild edits with an asynchronous formatter.
  The plugin uses the direct apply call and its own bounded rerun. Record this
  as SDK ergonomics, not a contract failure.
- Process output remains the lossy UTF-8 string covered by earlier findings.
  Rustfmt normally emits valid UTF-8, and an intentional replacement
  character in source is indistinguishable from loss. Log any new case; do
  not attempt to reverse the loss in the plugin.

No finding authorizes a plugin-specific host edit without review. Deferred
findings stay in the roadmap rather than becoming hidden changes in this
plugin.

## Implementation order

1. Accept or revise the scope decisions above.
2. Add the crate, manifest, capability declarations, settings, command,
   autocmd registration, and eligibility result messages with tests.
3. Add the background job session, input transfer, output limits, deadline,
   cancellation, cleanup, and harness job cases.
4. Add line diffing, edit mapping, exact-revision apply, and bounded stale
   reruns with unit and harness cases.
5. Add after-save scheduling, the one-shot save guard, and save failure cases.
6. Run the real editor checks and performance gates with a large Rust input
   and the slow shim for timeout and kill.
7. Record findings, update roadmap status, add CI coverage, rebuild the
   artifact, and verify the whole workspace.

Keep commits structured by these steps. Do not modify `CHANGELOG.md`, existing
formatter defaults, or unrelated examples. If the plan expands into a general
formatter registry, a new host interface, or core formatter behavior, stop and
reduce it or split a separate design.
