# Surround plugin plan

Status: proposed implementation plan for the second slice in
`docs/design/plugin-forcing-wave.md`. The plan uses the existing
`kawi:plugin@0.15.0` contract. It adds no host function, WIT change, or edit,
undo, or event-loop redesign. A missing interface or a required host change
stops implementation and becomes a separate architecture proposal.

## Outcome

Surround adds a delimiter pair around a normal-mode word or a linear visual
selection, or replaces the delimiter pair immediately around that target. It
performs the change as one revision-checked edit and then restores the cursor
or the selection around the original content. It has no prompt, pending
target input, text objects, arbitrary delimiters, or formatting.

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
| `editor.commands` | `true` | Register add and change commands |
| `editor.keymaps` | `true` | Bind complete normal and visual chords |
| `editor.read` | `true` | Read active state and the lines at target boundaries |
| `editor.write` | `true` | Apply the two non-overlapping edits once |
| `editor.control` | `true` | Permission probe and cursor or selection restoration |
| `ui.message` | `true` | Invalid target, missing pair, stale, or denied feedback |

It declares no buffer-list, buffer-open, window, filesystem, process, overlay,
or insert-mode capability. Edits address only the active buffer through
`editor-write.apply-edit`.

## Commands and keymaps

The plugin registers 16 runtime commands: generic `add` and `change`, plus one
fixed command for each family and operation, such as `add-parens` and
`change-braces`. Commands are exposed as `surround.<id>`.

A generic command requires exactly one runtime argument, a string whose trimmed
value is one supported open or close token. A close token selects the same
family as its open token; quotes select the symmetric family. This lets the
command line supply the delimiter that a keymap cannot pass, for example
`:surround.add (` and `:surround.change [`. Any other argument count or token
is rejected without editor calls that mutate state.

A fixed command encodes the operation and new family in its id. Default keymaps
call fixed commands with no arguments, so the delimiter never comes from a
pending key sequence. A fixed command rejects any argument supplied through
the command line.

Default bindings exist in normal and visual modes:

| Operation | Keys | Example |
| --- | --- | --- |
| Add | `<leader>u` followed by an opening token | `<leader>u(`, `<leader>u<lt>` |
| Change | `<leader>U` followed by an opening token | `<leader>U[`, `<leader>U<lt>` |

Only opening tokens are bound by default: `(`, `[`, `{`, `<`, `"`, `'`, and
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
requests only rows containing the target endpoints and any preceding row needed
to identify a scalar before a line-start boundary. Every `LineRange` reply must
match the state's buffer and revision. Line text is not retained beyond the
invocation. A response limit error, mismatched header, or position not on a
UTF-8 boundary aborts without a write.

Normal mode targets the maximal contiguous run of Unicode alphanumeric scalars
or `_` containing the cursor on its reported line. Punctuation and whitespace
separate words. A cursor not on such a scalar has no target. This is a lexical
word under the cursor, not a Vim text object, and it never crosses a line
ending.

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

Change inspects only the scalars immediately outside the target on the same
logical lines:

- The scalar immediately before the start must be an opening token, unless it
  is a symmetric quote. A target starting at column zero has no preceding
  scalar on its line and cannot be changed.
- The scalar immediately after the exclusive target end must be the matching
  close token on the end row. A target ending at the line end has no following
  scalar on that line and cannot be changed.
- The pair must be one of the seven supported families. Mismatched pairs and
  multi-character delimiters are rejected.
- Replacing a pair with the same family is rejected without an edit.

Change uses two one-scalar replacements for the existing pair. Delimiters are
ASCII, so their UTF-8 and display widths are both one byte. Nested pairs are
not searched: only the immediate pair is replaced. Whitespace between a
delimiter and the target makes it not immediate and is not trimmed.
Backslashes, comments, strings, and language syntax are not interpreted, so an
escaped or commented delimiter is treated like any other adjacent scalar.

All edits use line and UTF-8 byte-column positions from the original revision.
Add uses two zero-width insertions. Change uses two one-byte replacements.
Both edits are non-overlapping and ordered, and the host receives them in one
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
   original word character, shifted when the opening token precedes it. Visual
   mode calls `set-selection` with endpoints covering the original content,
   shifted past the opening token for add and unchanged for change. A visual
   restore enters ordinary visual mode because that is the only mode
   `set-selection` creates.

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
inserted delimiters or restore both replaced delimiters together; redo must
reapply both. Cursor and selection restoration after undo or redo is host
behavior and is not promised by the plugin.

## Failure and reporting rules

Expected failures are one short, static message through `ui.message`, followed
by a successful command return with `Argument::Null`. These cover an invalid or
missing generic delimiter, an unsupported mode, no normal-mode word, an empty
visual target, no immediate matching pair, the existing family for change, a
stale revision, a denied capability, an invalid or oversized read, and restore
failure. Messages identify the failure class and never echo buffer text or raw
host diagnostics. An unknown runtime command id is a protocol error rather
than a user failure.

A failed message call is propagated, never swallowed. Pre-edit failures still
leave the editor unchanged when `ui.message` is denied. A successful edit sends
no message. Because commands are stateless and finish within one invocation,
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
- `plan.rs`: pure operation planning for add and change, including adjacency
  checks, the two edits, direction, and restoration data.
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
- Change tests cover all seven matching pairs, all mismatched pairs, same-family
  rejection, adjacent-only detection, nested pairs, selection immediately
  inside and outside existing pairs, and targets touching line boundaries.
- Plan tests apply the two edits to fixture text and check the exact result for
  empty, one-scalar, multi-scalar, multiline, and multi-byte targets. They prove
  input order and overlapping ranges cannot reach the host.
- Restoration tests map first and last content scalars through insertion and
  replacement, including a last scalar that is a line ending, reversed
  direction, fallback direction, and non-endpoint raw cursors from expanded
  visual-line state.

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
- Normal add and change preserve the cursor on the original word character.
  Visual add and change keep the original content selected without including
  the new delimiters. Forward and reverse ordinary visual selections restore
  their direction.
- Multiline and line-end selections add and replace delimiters at the defined
  endpoints. Visual-line and visual-block inputs restore as ordinary visual
  ranges with the documented linear semantics.
- A missing word, empty selection, missing or mismatched pair, same-family
  change, and unsupported mode produce feedback and change neither text nor
  selection nor undo history.
- One undo removes both delimiter changes together and one redo reapplies both.
  A second undo does not step between the opening and closing edit.
- A conflicting user mapping leaves the command usable. A command registration
  failure leaves no keymap. Stop or disable removes every command and shortcut;
  a fresh load restores them.

Revoke each newly used capability in a separate app test and compare snapshots
of text, revision, cursor, selection, undo state, and registrations. A denied
`editor.read`, `editor.write`, or `editor.control` must make no edit; control
denial must occur before apply. Denied command registration must leave no
keymaps, and denied keymap registration must leave commands usable. Denying
`ui.message` during a pre-edit failure must leave text unchanged. Expected
messages are not counted as mutations. Stale and denied replies use the
scripted protocol layer because no external input can interleave with one
synchronous invocation.

### Gate workload

Add a release-only Surround measurement using the actual built example in
release Kawi and the paced keypress machinery shared with the fuzzy gate. The
workload uses a deterministic multi-thousand-line text buffer so an accidental
whole-buffer read is visible, resets the target, cursor, and selection outside
the timed interval, and sends complete chords through the real terminal loop
with deterministic 20-40 ms pacing. At least 1,000 normal-mode and 1,000
visual-mode presses alternate add and change so every sample edits and remains
within a stable file size. A baseline run with the plugin disabled sends the
same paced keys in the same modes.

The harness compares plugin and baseline keypress-to-visible-commit p99, peak
guest linear memory, and host edit and plugin accounting against the
forcing-wave limits. The added p99 must stay under 5 ms and total memory under
64 MB. The gate records separate normal, visual, and large-line results rather
than hiding a slow path in an average. Timing assertions stay out of ordinary
tests. Record only worst-of-three release results after implementation.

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
  capture surfaces.
- There is no atomic edit-plus-restore operation. One write and ordinary undo
  grouping are available, but cursor or selection restoration is a separate
  control call that can fail after the edit succeeds.

## Implementation order

1. Add the independent example crate, manifest, runtime command and keymap
   registration, startup activation, and command-line delimiter dispatch.
   Prove conflict handling and host removal.
2. Implement and test delimiter parsing, word and visual targets, local scalar
   arithmetic, operation planning, and restoration positions as pure modules.
3. Add the session sequence with state and line verification, the control
   probe, one non-retrying write, restoration, and static feedback.
4. Add protocol conformance scenarios, then app integration, undo, conflict,
   stale, and capability-denial tests through the real component.
5. Build the released component, run the paced gate and memory workload, and
   record the worst of three runs. Do not relax a forcing-wave limit without
   changing the forcing-wave design.
