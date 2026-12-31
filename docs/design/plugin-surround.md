# Surround plugin plan

Status: proposed implementation plan for the second slice in
`docs/design/plugin-forcing-wave.md`. The plan uses the existing
`kawi:plugin@0.15.0` contract. It adds no host function, WIT change, or edit,
undo, or event-loop redesign. A narrow frame-scheduling fix does not count as a
redesign. It is allowed only after a measurement shows it is needed, as a
separate commit with its own justification. If it needs more than a change to
when a frame is drawn, or if another interface or host change is required,
implementation stops and becomes a separate architecture proposal.

## Outcome

Surround adds a delimiter pair around a normal-mode word or a linear visual
selection. It also replaces or deletes a pair: the nearest pair enclosing the
cursor on its line in normal mode, or the pair immediately around the selection
in visual mode. It performs each operation as one revision-checked edit and
then restores the cursor or the selection around the original content. It has
no prompt, pending target input, motions, text objects, arbitrary delimiters,
or formatting.

The plugin is `examples/plugins/surround`. It is an independent crate outside
the root workspace, using the published SDK 0.15.0 contract with no extra
dependencies. Its manifest name is `surround`.

The supported delimiter families are one scalar each:

| Family | Open | Close | Command suffix |
| --- | --- | --- | --- |
| Parentheses | `(` | `)` | `parens` |
| Brackets | `[` | `]` | `brackets` |
| Braces | `{` | `}` | `braces` |
| Angles | `<` | `>` | `angles` |
| Double quotes | `"` | `"` | `double-quotes` |
| Single quotes | `'` | `'` | `single-quotes` |
| Backticks | `` ` `` | `` ` `` | `backticks` |

Startup activation runs `init` so runtime commands and default keymaps exist
before the first key. Stop, restart, and disable remove them; the plugin does
not unregister them itself. The guest keeps no state between commands and
starts no background work.

## Capabilities

The manifest declares only:

| Capability | Declaration | Use |
| --- | --- | --- |
| `editor.commands` | `true` | Register add, change, and delete commands |
| `editor.keymaps` | `true` | Bind complete normal and visual chords |
| `editor.read` | `true` | Read active state, the cursor line, and lines at target boundaries |
| `editor.write` | `true` | Apply the two non-overlapping edits once |
| `editor.control` | `true` | Permission probe and cursor or selection restoration |
| `ui.message` | `true` | Startup warning when a default keymap cannot be installed |

It declares no buffer-list, buffer-open, window, filesystem, process, overlay,
or insert-mode capability. Edits address only the active buffer through
`editor-write.apply-edit`.

## Commands and keymaps

The plugin registers 17 runtime commands: generic `add` and `change`, one
fixed add and one fixed change command for each family, such as `add-parens`
and `change-braces`, and `delete`. Commands are exposed as `surround.<id>`.

A generic command requires exactly one runtime argument, a string whose trimmed
value is one supported open or close token. A close token selects the same
family as its open token; quotes select the symmetric family. This lets the
command line supply the delimiter that a keymap cannot pass, for example
`:surround.add (` and `:surround.change [`. Any other argument count or token
is rejected without editor calls that mutate state.

A fixed command encodes the operation, and for add and change the new family,
in its id. `delete` is a fixed command that removes whichever pair it finds.
Default keymaps call fixed commands with no arguments, so the delimiter never
comes from a pending key sequence. A fixed command rejects any argument
supplied through the command line.

Default bindings exist in normal and visual modes:

| Operation | Keys | Example |
| --- | --- | --- |
| Add | `<leader>u` followed by an opening token | `<leader>u(`, `<leader>u<lt>` |
| Change | `<leader>U` followed by an opening token | `<leader>U[`, `<leader>U<lt>` |
| Delete | `<leader>ud` | `<leader>ud` |

Add and change bind only opening tokens: `(`, `[`, `{`, `<`, `"`, `'`, and
`` ` ``. Angle brackets use the `<lt>` key notation. The `u` and `U` leader
roots are not used by built-in leader groups, so the plugin adds no prefixes
to built-in leader actions. Each chord is complete; a token without a binding
is not captured by the plugin and follows normal keymap fallback.

All commands are registered in fixed order before any keymap. A failed command
registration returns an initialization error and no keymap is attempted; host
cleanup owns any partial registrations. A failed keymap, usually because a
user mapping already owns the keys, leaves every command registered and does
not stop later bindings from being attempted. If any binding fails, one
warning reports the first failed key and the total count through `ui.message`.
Failure to deliver that warning fails initialization. If no binding fails, no
startup message is sent.

## Target selection

An invocation first reads `get-state(false)`. Only `normal` and `visual` modes
are supported. Insert, replace, command, search, or an unknown mode is rejected
before any mutation. The reported buffer and revision are kept for every call
in the invocation.

The plugin reads single lines rather than including full buffer text. It
requests only rows containing the target endpoints, the cursor row for a
normal-mode pair search, and any preceding row needed to identify a scalar
before a line-start boundary. Every `LineRange` reply must
match the state's buffer and revision. Line text is not retained beyond the
invocation. A response limit error, mismatched header, or position not on a
UTF-8 boundary aborts without a write.

Normal-mode add targets the maximal contiguous run of Unicode alphanumeric
scalars or `_` containing the cursor on its reported line. Punctuation and
whitespace separate words. A cursor not on such a scalar has no target. This is
a lexical word under the cursor, not a Vim text object, and it never crosses a
line ending. Normal-mode change and delete do not use the word; they use the
pair search below.

Visual mode targets the linear range reported by the host:

- The reported selection is ordered. Its start is the first included position.
- When the end position lies before the end of its line, one scalar at the end
  is included. When it lies at the line end, the line ending is excluded.
- The target is every scalar from start through that included end, including
  line endings between different rows. An empty range is rejected.
- Visual-line state arrives already expanded to line boundaries, so this rule
  preserves the selected lines without wrapping the final line ending.
- Visual-block state arrives as the two diagonal endpoints, not as a
  rectangle. The range between those endpoints is used as the linear target.

The plugin cannot distinguish visual, visual-line, and visual-block modes from
plugin state: the host reports all three as `visual`. It therefore cannot
reject block selections or preserve the original submode. Surrounding a block
uses the linear span between its reported endpoints. Changing that behavior
requires a host contract change and is outside this slice.

## Delimiter operations

Add inserts the requested open token at the target start and close token at
the exclusive target end. It always nests inside any existing pair. It adds no
spacing, indentation, or line breaks.

Change and delete first locate one existing pair.

In normal mode the plugin searches only the cursor line:

- Brackets are matched by nesting, each family on its own. A closing token
  pairs with the nearest unmatched opening token of its family. Unmatched
  tokens are ignored.
- Quotes are paired in order from the start of the line, separately for each
  quote character: first with second, third with fourth. An unpaired last quote
  is ignored. A `'` with a word scalar on both sides is an apostrophe, not a
  delimiter, as in `don't`.
- `<` counts only when a non-whitespace scalar follows it. `>` counts only when
  a non-whitespace scalar precedes it and it is not part of `->` or `=>`. This
  keeps spaced comparisons and arrows from being read as delimiters.
- A pair encloses the cursor when the cursor is on either delimiter or between
  them. Among enclosing pairs, the one with the rightmost opening token wins.

In visual mode the plugin inspects only the scalars immediately outside the
selection:

- The scalar immediately before the start must be an opening token. A target
  starting at column zero has no preceding scalar on its line.
- The scalar immediately after the exclusive target end must be the matching
  close token on the end row. A target ending at the line end has no following
  scalar on that line.
- Whitespace between a delimiter and the selection is not trimmed.

The pair must be one of the seven supported families. Multi-character
delimiters are not supported. Changing to the same family is rejected without
an edit.

Change uses two one-scalar replacements and delete uses two one-scalar
removals. Delimiters are ASCII, so their UTF-8 and display widths are both one
byte. Backslashes, comments, strings, and language syntax are not interpreted.
An escaped quote, a trailing apostrophe as in `users'`, or a Rust lifetime can
therefore pair wrongly, and a bracket inside a string counts.

All edits use line and UTF-8 byte-column positions from the original revision.
Add uses two zero-width insertions. Change uses two one-byte replacements.
Delete replaces two one-byte ranges with empty text. Both edits are
non-overlapping and ordered, and the host receives them in one
`apply-edit` call. Multi-byte target and surrounding text is never split.

## Edit, probe, and restoration order

The host sequence is fixed:

1. Read state and local lines, then derive a complete plan of two edits and the
   desired restore positions. Every rejection discovered here returns before
   any control or write call.
2. Probe `editor.control` by calling `set-cursor` with the state's current
   buffer and cursor. This same-position call does not change text, mode,
   selection, or cursor. Its returned state must match the input; denial or a
   mismatch returns without an edit.
3. Apply the two edits once with `editor-write.apply-edit`, using the captured
   buffer and original revision. Do not use `apply-edit-with-retry`. A stale
   revision rejects the edit; rebuilding a target from a newer buffer could
   surround text the user did not select.
4. Restore through the returned state. Normal mode calls `set-cursor` on the
   original character, shifted right when add inserts before it and left when
   delete removes a token before it. Change replaces one byte with one byte, so
   the cursor keeps its position, including on a replaced delimiter. A cursor
   on a deleted opening delimiter moves to the first content scalar, and on a
   deleted closing delimiter to the last. When the pair was empty, it moves to
   where the opening delimiter was, clamped to the last scalar of the line, or
   column zero on an empty line. Visual mode calls `set-selection` with
   endpoints covering the original content, shifted past the opening token for
   add, unchanged for change, and back by one byte on the opening token's row
   for delete. A visual restore enters ordinary visual mode because that is the
   only mode `set-selection` creates.

The probe prevents a denied control capability from allowing an edit whose
restore must then fail. A denied read, line read, control probe, or write
therefore leaves buffer text, revision, selection, and cursor unchanged.

The probe does not duplicate the write's validation. If the write succeeds but
the restore call later fails, the text edit remains and cannot be rolled back
without a second edit. The plugin reports that the surround was applied but
restoration failed and does not issue another write.

For visual restoration, the ordered state endpoints are converted to a
selection covering the target's first and last content scalars. This mapping
includes content whose last scalar is a line ending; the endpoint is placed on
that scalar, not on the inserted close token or the next line. The host
`set-selection` input treats its two positions as anchor and head, while
`get-state` reports ordered endpoints. The plugin uses that difference to pass
the head at the lower endpoint when the original cursor was the lower
endpoint, and at the upper endpoint otherwise. If the raw cursor does not
identify an endpoint because visual-line state expanded it, the cursor row
chooses the lower side for a multiline range; a single-line visual-line range
restores forward. The returned state must show the expected new revision,
`visual` mode, ordered endpoints, and head cursor. Exact visual-line and
visual-block submode and interior cursor restoration are not available through
this contract.

The single write call records one undo boundary in Kawi. The probe and restore
calls do not edit the buffer and add no undo entries. Undo must remove both
inserted delimiters, or restore both replaced or deleted delimiters, together;
redo must reapply both. Cursor and selection restoration after undo or redo is
host behavior and is not promised by the plugin.

## Failure and reporting rules

A failed command returns an error carrying one short, static, user-facing
message. Returning an error lets the host report the failure and stops any
macro or `keys.send` sequence that invoked the command before its next key.
These failures cover an invalid or missing generic delimiter, an unsupported
mode, no normal-mode word for add, an empty visual target, no matching pair,
the existing family for change, a stale revision, a denied capability, an
invalid or oversized read, and restore failure. Error messages identify the
failure class and never echo buffer text or raw host diagnostics. An unknown
runtime command id is an error rather than a user failure.

A successful command returns `Argument::Null` and calls no `ui.message`. A
failed command does not also call `ui.message`; the returned error is its single
feedback path, so the host shows one message and input sequencing sees the
failure. Messages are not counted as edits. If an edit succeeds but restoration
later fails, the returned error says the surround was applied but restoration
failed; the text edit remains and no second write is issued.

`ui.message` remains for the startup warning when a default keymap cannot be
installed. A failed warning call is propagated, never swallowed, and fails
initialization. Because commands are stateless and finish within one invocation,
stop or disable has no guest-owned overlay, job, or timer to clean up; the host
removes the command and keymap registrations.

## Module layout

The example crate separates pure selection and edit logic from WIT calls:

- `lib.rs`: lifecycle exports, registration, dispatch, and static failure
  messages.
- `delimiter.rs`: the seven families, delimiter parsing, command suffix and
  default-key tables.
- `target.rs`: normal word selection, visual range normalization, endpoint
  scalar arithmetic, and restore positions from local lines.
- `pair.rs`: the normal-mode enclosing-pair search and the visual adjacent-pair
  check.
- `plan.rs`: pure operation planning for add, change, and delete: the two
  edits, direction, and restoration data.
- `session.rs`: the only host-driving module, including verification of each
  reply, the control probe, one write, restoration, and failure mapping.

Pure modules have no WASM runtime dependencies. No production trait layer is
added only for testing.

## Test harness and coverage

### Pure example tests

Native tests in the example crate cover the guest logic without Kawi:

- Delimiter tests cover every open, close, and symmetric token, trimming,
  missing or multiple arguments, unsupported punctuation, and fixed-command
  rejection of arguments.
- Word target tests cover ASCII and Unicode letters, digits, underscore,
  punctuation boundaries, line starts and ends, empty lines, and cursors not on
  a word scalar.
- Visual target tests cover forward and reverse endpoints, single and multiple
  rows, line-end exclusion, empty selections, selections ending on or starting
  at a line boundary, and multi-byte text at both endpoints.
- Visual pair tests cover all seven matching pairs, all mismatched pairs,
  adjacent-only detection, selection immediately inside and outside existing
  pairs, and targets touching line boundaries.
- Normal pair search tests cover the cursor inside, on each delimiter, and
  outside; same-family and mixed nesting; `"hello world"` with the cursor on a
  word and on the space; two strings with the cursor between them; unmatched
  tokens; `a < b && c > d`, `->`, and `=>`; `"don't" "won't"`, `users'`, and
  Rust lifetimes; and multi-byte content.
- Change tests cover same-family rejection in both modes.
- Plan tests apply the two edits to fixture text and check the exact result for
  empty, one-scalar, multi-scalar, multiline, and multi-byte targets. They prove
  input order and overlapping ranges cannot reach the host.
- Restoration tests map first and last content scalars through insertion,
  replacement, and removal, including a last scalar that is a line ending,
  reversed direction, fallback direction, non-endpoint raw cursors from
  expanded visual-line state, cursors on a replaced or deleted delimiter, and
  empty pairs.

### Scripted protocol harness

Reuse `crates/kawi-plugin/tests/conformance` for the call sequence that no
single host method can exercise. Add scenarios that:

- prove state and line headers are checked, and a stale or mismatched reply
  stops before the control probe or write;
- deny the control probe and prove no apply call follows, and deny apply after
  a successful probe and prove no restore call follows;
- return stale or invalid-position from apply and prove the guest does not
  retry or restore;
- fail `set-selection` after a successful apply and prove the guest reports the
  partial result without a second write;
- pass reversed restore endpoints and verify the guest expects the returned
  mode, endpoints, and cursor it asked for.

### Scripted app harness

Reuse the real `App`, component-loading, snapshot, and capability helpers built
for the fuzzy finder. Extract a shared helper only where Surround is the second
consumer. Load the built example component and test real Kawi state:

- Every fixed normal and visual chord performs its operation, and the generic
  command line form accepts open and close tokens. A fixed command with a
  trailing argument leaves state unchanged.
- Normal add and delete keep the cursor on the original character and change
  keeps its position. A cursor on a deleted delimiter follows the restoration
  rules. Visual add, change, and delete keep the original content selected
  without including delimiters. Forward and reverse ordinary visual selections
  restore their direction.
- Multiline and line-end selections add, replace, and delete delimiters at the
  defined endpoints. Visual-line and visual-block inputs restore as ordinary
  visual ranges with the documented linear semantics.
- A missing word, empty selection, missing or mismatched pair, same-family
  change, and unsupported mode return errors with static messages and change
  neither text nor selection nor undo history.
- A failing command returns an error and stops the remaining keys of a macro or
  `keys.send` sequence. In particular, no matching pair returns an error rather
  than success and stops the keys that follow it.
- One undo removes both delimiter changes together and one redo reapplies both.
  A second undo does not step between the opening and closing edit.
- A conflicting user mapping leaves the command usable. A command registration
  failure leaves no keymap. Stop or disable removes every command and shortcut;
  a fresh load restores them.

Revoke each newly used capability in a separate app test and compare snapshots
of text, revision, cursor, selection, undo state, and registrations. A denied
`editor.read`, `editor.write`, or `editor.control` must make no edit; control
denial must occur before apply. Denied command registration must leave no
keymaps, and denied keymap registration must leave commands usable. Command
failures use returned errors, so denying `ui.message` does not affect their
reporting or leave text changed; denial of the startup keymap warning must fail
initialization. Expected failure errors are not counted as mutations. Stale and
denied replies use the scripted protocol layer because no external input can
interleave with one synchronous invocation.

### Gate workload

Add a release-only Surround measurement using the actual built example in
release Kawi and the paced keypress machinery shared with the fuzzy gate. The
workload uses a deterministic multi-thousand-line text buffer so an accidental
whole-buffer read is visible, resets the target, cursor, and selection outside
the timed interval, and sends complete chords through the real terminal loop
with deterministic 20-40 ms pacing. Timing starts at the chord's last key and
ends at the first frame that shows the edit. At least 1,000 normal-mode and
1,000 visual-mode samples cycle add, change, and delete, so every sample edits
and each cycle returns the file to its starting size. The baseline times a
built-in edit in the same mode that visibly changes the target, such as toggle
case, with the same pacing.

The harness compares plugin and baseline keypress-to-visible-commit p99, peak
guest linear memory, and host edit and plugin accounting against the
forcing-wave limits. The added p99 must stay under 5 ms and total memory under
64 MB. The gate records separate normal, visual, and large-line results rather
than hiding a slow path in an average. Timing assertions stay out of ordinary
tests. Record only worst-of-three release results after implementation.

### Verified gate results

Recorded on 2026-12-29 at commit `c2db8b7b` on the
[forcing-wave test machine](plugin-forcing-wave.md#test-machine-and-files),
with normal desktop processes running. The harness ran three times with 1,002
samples per workload and run:

```sh
cargo test --release -p kawi --test fuzzy_gate surround_gate_meets_forcing_wave_limits -- --ignored --nocapture --test-threads=1
```

All limits passed on the worst run. Worst values are selected independently
per metric, so a plugin reference and its baseline reference can come from
different runs.

| Metric | Worst of 3 | Limit |
| --- | ---: | ---: |
| Normal plugin p99 | 4.009 ms | reference |
| Normal baseline p99 | 3.675 ms | reference |
| Added normal p99 | 0.818 ms | <= 5 ms |
| Visual plugin p99 | 4.002 ms | reference |
| Visual baseline p99 | 3.400 ms | reference |
| Added visual p99 | 0.801 ms | <= 5 ms |
| Large-line plugin p99 | 16.510 ms | reference |
| Large-line baseline p99 | 14.211 ms | reference |
| Added large-line p99 | 3.277 ms | <= 5 ms |
| Peak normal/visual memory | 1.06 MiB (1,114,112 bytes) | < 64 MiB |
| Peak large-line memory | 1.19 MiB (1,245,184 bytes) | < 64 MiB |

The peak memory totals were 1,114,112 guest bytes for normal and visual
workloads and 1,245,184 guest bytes for the large-line workload, with zero job,
event, and overlay bytes.

The paced measurements exposed the host edit path: applying a plugin edit
rebuilt the whole rope and diffed it char by char, adding several milliseconds
on the 5,000-line and 64 KiB workloads. The buffer now applies validated text
edits in place and journals one change, without changing the plugin or host
contract.

## Contract findings to carry forward

These are existing limitations to document from this slice, not reasons to add
plugin-specific host functions:

- Plugin state reports all visual submodes as `visual`. Visual-line selection
  arrives line-expanded, visual-block arrives as a diagonal range, and neither
  submode can be detected or restored exactly. The plugin defines a linear
  visual target and restores ordinary visual mode.
- A visual endpoint at line end cannot distinguish a linewise boundary from a
  charwise cursor at that column. Both exclude the line ending in this plan.
- `set-selection` treats its start and end fields as anchor and head, while
  `get-state` returns ordered endpoints. This permits reversed restoration but
  is not symmetric with the state representation.
- `get-state(true)` copies the whole active buffer, so the plugin reads state
  without text and requests only endpoint lines with `get-lines`. Positions do
  not carry line lengths; local line reads are required to identify the scalar
  at an endpoint and to advance one scalar with UTF-8 byte columns.
- Runtime commands always accept trailing command-line text, even when a
  command intends to take no argument. Fixed commands therefore validate their
  argument list in the guest.
- There is no pending-key-sequence, text-object, or target-prompt API. Complete
  fixed-modifier chords and command-line delimiter arguments are the available
  capture surfaces. Motion and text-object targets need a generic
  operator-pending API. The proposal is in
  `docs/design/plugin-operator-pending.md`, reviewed at go/no-go. Do not build
  it in this slice.
- There is no atomic edit-plus-restore operation. One write and ordinary undo
  grouping are available, but cursor or selection restoration is a separate
  control call that can fail after the edit succeeds.

## Implementation order

1. Check keymap command latency before writing surround. Bind a throwaway
   plugin command that makes one `apply-edit` to a key and time it against a
   built-in edit with the paced harness, ending each sample at the frame that
   shows the edit. If added p99 exceeds 5 ms because of frame scheduling, fix
   it for key-invoked plugin commands in a separate commit: hold the frame
   until the command finishes or 16 ms passes.
2. Add the independent example crate, manifest, runtime command and keymap
   registration, startup activation, and command-line delimiter dispatch.
   Prove conflict handling and host removal.
3. Implement and test delimiter parsing, word and visual targets, pair search,
   local scalar arithmetic, operation planning, and restoration positions as
   pure modules.
4. Add the session sequence with state and line verification, the control
   probe, one non-retrying write, restoration, and static failure errors.
5. Add protocol conformance scenarios, then app integration, undo, conflict,
   stale, and capability-denial tests through the real component.
6. Build the released component, run the paced gate and memory workload, and
   record the worst of three runs. Do not relax a forcing-wave limit without
   changing the forcing-wave design.
