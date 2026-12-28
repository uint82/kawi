# Synthetic input ordering with plugin commands

Status: proposed for review before the Surround go/no-go decision. This document
does not authorize implementation. It records a confirmed defect in macro and
`keys.send` replay and proposes an input-ordering change.

## Problem

Synthetic keys do not wait for a plugin command before executing the next key.
A recorded sequence such as `<leader>u(` followed by `w` moves the cursor with
`w` before the plugin's wrap-word command runs. The plugin then wraps the word
now under the cursor, not the word under the cursor when `<leader>u(` was
replayed. No error is reported.

The same defect exists in `keys.send`. `send_synthetic_chords` feeds keys
through `handle_key_inner` in a tight loop. A mapping that sends
`<leader>u(w` therefore also wraps the wrong word. Ordering only macro keys
would leave that path broken.

This affects any plugin command in a macro or `keys.send` sequence that edits
editor state from host calls, whether its invocation starts immediately, waits
behind earlier work for the same plugin, or is coalesced into a queued
invocation. It is not specific to Surround.

### Confirmed reproduction

A temporary probe plugin bound `<leader>u(` to wrap the word at the cursor in
parentheses. The buffer was `alpha beta`. Recording the keys `<leader>u(` and
`w` produced the macro ` u(w` (space, `u`, `(`, `w`). After recording, the buffer
was `(alpha) beta` at cursor `(0, 1)` and no message was shown. After undo and
returning the cursor to `(0, 0)`, replaying `@a` produced:

- text: `alpha (beta)`
- cursor: `(0, 7)`
- message: none

The expected text was `(alpha) beta`. The trailing `w` ran first, so the plugin
wrapped `beta` instead of `alpha`. The temporary probe and test were removed
after this observation; permanent macro and `keys.send` regression tests remain
to be added with the fix.

### Current code path

`App::replay_macro` and `App::replay_macro_keys` in
`crates/kawi/src/app/macro_ops.rs` decode the register, increment
`synthetic_input_depth`, and call `process_replayed_key` for every key
synchronously. `App::handle_send_keys` reaches `send_key_chords` and
`send_synthetic_chords` in `crates/kawi/src/app.rs`, which similarly increments
`synthetic_input_depth` and feeds every key through `handle_key_inner` without
returning to the event loop.

In both loops, a mapping that resolves to a plugin command calls
`App::run_plugin_command`, which starts or queues an asynchronous host
invocation and returns. The synthetic loop immediately feeds the remaining
keys, changing the editor before the worker's host requests and completion
arrive. Plugin events are processed later by `poll_plugins` in the event loop.

The frame wait added for key-invoked plugin edits does not fix this. It briefly
holds drawing after normal key input, ends at `FRAME_INTERVAL`, and does not
hold later synthetic keys. Even an unbounded version inside the current
synchronous loops would block drawing and input, and could not safely handle a
plugin waiting for interactive UI.

## Goals

- A plugin invocation accepted while dispatching an injected key must finish
  its direct work before the next injected key is processed. This applies to
  every injected key, from macro replay, `keys.send`, and nested sequences that
  those keys start.
- Ordering must wait for completion or a terminal outcome, never for a fixed
  frame timeout.
- The event loop must remain able to service plugin requests, draw, run timers,
  and accept cancellation while synthetic input waits.
- From real input, only Ctrl-C interrupts a synthetic sequence. Other real
  key, paste, and mouse events wait in order; resize stays immediate.
- A failed plugin command stops the remaining synthetic keys.
- A plugin that opens interactive UI stops synthetic input, discards queued
  real input, and shows a visible message instead of waiting silently.
- Macros and `keys.send` sequences that do not invoke plugin commands must keep
  their current speed and must not draw once per key.
- Macro recording, counts, nested macros, registers, `keys.send` recursion
  rules, synthetic input rules, and repeat commands must keep their current
  meaning.

## Non-goals

- Allowing macros or `keys.send` to drive plugin prompts or focused overlays.
  Existing synthetic keys are deliberately ignored while plugin UI holds focus.
- Waiting for plugin timer callbacks, autocmds, jobs, or other asynchronous work
  triggered by a command. Only commands accepted while dispatching the injected
  key are ordered.
- Making plugin calls synchronous, changing WIT or the plugin SDK, or adding a
  new plugin-facing API.
- Grouping multiple plugin edits into one undo entry.
- Changing the draw delay or ordering for ordinary typed key input.

## Known limitation

Typed keys are not ordered against slow plugin commands. When a real key
invokes a slow plugin command, Kawi continues to accept later typed keys while
that command is still running. Fast typing can therefore overtake the earlier
command and a later key can observe or edit the document before that command's
change arrives. The current frame wait only moves drawing later for up to 16 ms;
it is not an ordering barrier.

Ordering ordinary typed key input would queue typing behind plugin work and
change interactive latency. That is outside this proposal. Only plugin commands
accepted from injected keys in an active synthetic sequence get the barrier.

## Proposed design

### Event-loop injection frames

Replace the synchronous macro and `keys.send` loops with injection frames owned
by the app and advanced by the event loop.

A frame stores its keys, current position, and source-specific state: macro
frames keep the remaining repetition count and replay depth, while `keys.send`
frames keep their existing expansion and recursion accounting. Each frame also
records which existing dispatch path its keys use, so macro replay keeps
`process_replayed_key` behavior and `keys.send` keeps `handle_key_inner`
behavior.

Starting a macro or handling a `keys.send` mapping validates and builds the
frame, pushes it, and returns to the event loop instead of looping over keys.
Nested macros, macros inside `keys.send`, and `keys.send` inside either push a
new frame at the calling key so the inner frame runs before the outer frame
resumes. The current macro depth limit and `keys.send` recursion limit apply to
active frames and retain their existing bounds. Counts repeat a macro frame's
keys, and later keys still see the state left by earlier keys and repetitions.

The event loop feeds the next injected key through that source's existing
dispatch path. Replay keys are still not recorded, and window-prefix and
plugin-UI bypass rules remain in those paths. `synthetic_input_depth` covers
only the dispatch of one injected key, not a waiting frame, so real input is
never treated as synthetic while a frame is paused.

Ready injected keys are drained in the same event-loop turn. Drawing is
requested only after the ready keys finish or the sequence pauses for a barrier,
so a macro or `keys.send` sequence without plugin commands adds no per-key
frames. If a keymap fallback expansion can invoke a macro or `keys.send`, it
must yield to the pushed frame before sending its next key. Otherwise a later
key from that expansion could overtake the new frame.

While an active synthetic frame has ready keys, they take priority over new
external input, including input already read into the same event batch. This
preserves the current behavior in which a macro triggered by a key completes
its ready keys before the next terminal input event is handled.

### Per-key command barrier

Every injected key forms a barrier scope, whether it came from a macro,
`keys.send`, or a nested sequence. Every plugin command accepted while that key
is dispatched adds a ticket to the barrier. The scheduler may feed the next
injected key only when every ticket in the barrier resolves successfully.

A ticket is needed rather than a plugin-name flag:

- An immediate start resolves successfully when that invocation returns a
  successful result.
- A queued command resolves when that specific queued entry completes, not
  when an earlier invocation for the same plugin finishes.
- A coalesced command attaches its ticket to the existing queued entry, so the
  barrier waits until that entry actually runs.
- A command rejected before host dispatch, including an unknown command, a
  capability denial, invalid arguments, or a full queue, adds no pending ticket
  but is a failed command and stops the sequence.
- A queued or running command whose plugin stops, is disabled, fails transport,
  exceeds its queue wait, is abandoned, or otherwise leaves the queue resolves
  its ticket as dropped or failed.

Tickets are app-local bookkeeping. The invocation completion event already
carries a request identifier, and queued entries can carry their tickets until
dispatch. A successful completion is the only continuation outcome. No host
function or WIT change is required. Completion, failure, and drop paths must
all resolve tickets; no path may leave a barrier stuck.

The barrier has no frame deadline. It stays pending while a tracked invocation
has neither completed nor handed control to interactive UI. Queue wait limits
and plugin timeouts still bound work where the host already applies them.

While a barrier is pending, the normal event loop continues. It processes plugin
host requests and completions, runs other event-loop work, draws when state
changed, and waits for the next wakeup or deadline. It never busy-waits. When
the barrier resolves successfully, synthetic input resumes before new external
input is processed.

Only commands accepted while dispatching the injected key are in its barrier.
A timer or autocmd that enqueues another plugin command while synthetic input
waits does not join the barrier. Waiting for those transitive effects would
require a broader definition of command completion and is a separate change.

### Stop on failure

A failed plugin command stops all remaining injected keys in the active
synthetic sequence stack. This matches Vim aborting a macro on error and matches
the current stop on a failed synchronous injected key. Stopping covers failure
returned by the guest, a capability denial, rejection before dispatch, a
dropped queued command, a transport failure, a timeout, or plugin stop, disable,
or reload canceling tracked work.

The failure is reported through the existing plugin diagnostic path. If a drop
or cancellation path otherwise only writes a log, it must show a visible
message when it stops synthetic input, so the stop is not silent. Invocations
that were already accepted are not canceled or rolled back by this stop; they
may still finish and make their own edits. No later key from the interrupted
sequence is dispatched.

If the barrier contains more than one command and one fails, failure stops
further injection immediately. Other already accepted commands keep their own
normal lifecycle. A synchronous failure from an injected key likewise stops
the remaining keys.

Surround must return an error for rejected operations so this rule works. In
particular, "no matching pair" can no longer report through `ui.message` and
return `Argument::Null`, because that looks like success to the host and lets
the rest of the macro run. The Surround plan is updated so its command failures
return errors with static messages.

### Interactive UI handoff

A tracked invocation can remain in flight because it is waiting for interactive
plugin UI, such as `ui.input`, `ui.confirm`, `ui.select`, `ui.picker`, or
`ui.overlay_wait`, or because its focused overlay is waiting for keys. Existing
`handle_key_inner` ignores synthetic keys while a plugin prompt or foreground
overlay is active, so continuing synthetic input would either deadlock the
barrier or silently consume recorded keys.

Interactive plugin UI therefore ends synthetic input instead of waiting in the
barrier. When a tracked invocation submits an interactive host request and
receives no immediate response, or before an injected key is fed while plugin
UI holds foreground focus, the scheduler drops all remaining injection frames,
discards every buffered key, paste, and mouse event, and shows a static visible
message. Use wording that names the interrupted source, such as
`Macro stopped: plugin UI opened` when a macro frame was interrupted, or
`keys.send stopped: plugin UI opened` when only a `keys.send` sequence was
interrupted.

Discarding the buffer prevents input received before a prompt appeared from
answering that prompt. A queued `y` or Enter must not confirm a `ui.confirm`
the user has not seen. Only input arriving after the handoff reaches the UI.
Resize events are not buffered and remain immediate.

The prompt or overlay stays open for the user, and the invocation remains able
to finish normally. Keys already applied before the handoff are not rolled
back. A plugin command that opens a non-focused overlay or only posts a message
and finishes does not transfer control. Its invocation resolves normally and
synthetic input continues. Synthetic input driving plugin UI remains out of
scope.

### Ctrl-C, queued input, and timeouts

Of real input, only Ctrl-C cancels an active synthetic sequence. While an
injection frame is active or waiting at a barrier, real key, paste, and mouse
events are buffered in arrival order and do not cancel, modify, or overtake the
injected keys. Paste and mouse input can change the buffer, cursor, or
selection, so they follow the same rule as keys. Resize events are not
buffered: they are handled immediately, do not cancel or modify the sequence,
and do not consume or reorder queued input.

After the sequence completes, fails, or is canceled by Ctrl-C, buffered key,
paste, and mouse events are handled in their original order before newer input.
Interactive UI handoff instead discards the buffer as described above. Whether
input arrived during a barrier therefore does not change the macro or
`keys.send` result.

Ctrl-C during an active synthetic sequence cancels all remaining injected keys
and frames. The Ctrl-C event is consumed as the interrupt and is not sent to
the editor. Buffered key, paste, and mouse events remain queued and become
eligible after the cancel. A plugin invocation already accepted before Ctrl-C
is not canceled by the key interrupt; it continues under its normal lifecycle.
Ctrl-C outside an active synthetic sequence keeps its existing behavior.

Mapping timeout is suspended while an injection frame is active, including
while a barrier waits. A complete multi-key mapping in a macro or `keys.send`
sequence must not lose its prefix because a plugin took longer than the user
mapping timeout. Completion, cancellation, failure, and handoff end that
suspension and reset synthetic-input pending mapping or prefix state. The
plugin queue wait and invocation timeout rules do not change.

## Boundaries

The change is concentrated in:

- `crates/kawi/src/app/macro_ops.rs`: macro injection frame state and scheduling
  instead of the synchronous replay loop.
- `crates/kawi/src/app.rs`: advancing injection frames and barriers in the
  event loop, queuing real key, paste, and mouse events, discarding that queue
  on interactive UI handoff, immediate resize handling, Ctrl-C cancellation,
  mapping timeout suspension, source-specific dispatch, and redraw or quit
  result handling. `handle_send_keys` queues a `keys.send` frame instead of
  running its own loop.
- `crates/kawi/src/app/window/app.rs`: replayed-key dispatch remains the entry
  point for macro keys.
- `crates/kawi/src/app/plugin/invoke.rs` and `queue.rs`: accept and resolve
  app-local command tickets across start, queue, coalesce, success, and failure
  outcomes.
- `crates/kawi/src/app/plugin/events.rs` and plugin UI handling: expose an
  interactive-wait handoff for tracked invocations without changing plugin
  behavior.

The plugin host, WIT contract, SDK, and macro register encoding do not change.
Existing key-invoked frame waiting keeps its own state and deadline. Surround
changes only its command failure policy in its plan, not its host contract.
Ordinary terminal key, paste, and mouse handling keeps its existing ordering
outside the synthetic-input queueing rules above. Resize handling remains
immediate.

## Alternatives rejected

- **Wait inside the macro loop until the plugin finishes.** This fixes only
  macros, blocks drawing, plugin events, timers, and input unless the loop
  reimplements the event loop, and still needs an interactive-UI policy.
- **Give `keys.send` a separate synchronous wait.** This duplicates the macro
  ordering logic and would not cover nested macro and `keys.send` frames
  uniformly. Every injected key needs the same barrier.
- **Remove or extend the frame deadline for synthetic input.** A frame deadline
  is not a completion signal. Waiting forever inside one key handler freezes
  the editor, while a longer fixed delay remains nondeterministic.
- **Sleep briefly after each injected key.** This adds latency to every macro
  and `keys.send` sequence and still fails when a plugin is slow, queued, or
  waiting for input.
- **Yield one injected key per frame.** This is deterministic only for short
  commands, can make a sequence take seconds, and changes rendering and input
  timing for all macros.
- **Let real key, paste, or mouse input cancel replay.** The result would
  depend on whether input happened to arrive during a barrier. Ctrl-C is the
  explicit interrupt; other input waits and runs afterward.
- **Continue after a failed command.** It leaves a partly applied macro looking
  successful and disagrees with the stop on a failed synchronous key. Error
  results must stop the sequence.
- **Wait for the whole plugin to be idle.** That waits for unrelated timed or
  queued work and can starve synthetic input. Tickets for the accepted command
  are narrower and release on the exact terminal outcome.
- **Make plugin commands synchronous.** Host requests need the main event loop
  to answer them, and interactive UI cannot complete inside a blocking call.

## Test plan

The permanent regression suite should cover:

- The confirmed wrap-word sequence as a macro: replaying `<leader>u(` followed by
  `w` wraps `alpha`, not `beta`, with no error.
- The same sequence through a mapping that uses `keys.send` to send
  `<leader>u(w`: the `w` waits until the wrap command finishes, so the result is
  `(alpha) beta`, not `alpha (beta)`.
- An immediate, a queued, and a coalesced plugin command, each followed by a
  motion in the same macro or `keys.send` sequence. A controlled fixture delays
  completion so the test proves the motion does not run before the command.
- Event-loop progress while waiting: a plugin request is answered, a redraw is
  possible, and the barrier then releases without waiting for a frame deadline.
- Interactive handoff for prompt and focused-overlay waits: remaining synthetic
  keys are discarded, queued key, paste, and mouse events are dropped, and a
  confirm-approving `y` or Enter buffered before a prompt opens does not answer
  it. The UI remains open, only later user input drives it, and the visible stop
  message identifies the interrupted source.
- A non-Ctrl-C key, paste, or mouse event arriving during a barrier is buffered,
  does not cancel the sequence, and does not overtake pending injected keys.
  After the sequence finishes, queued events run in arrival order.
- A resize event arriving during a barrier is handled immediately, does not
  cancel or reorder queued key, paste, or mouse events, and leaves the sequence
  result unchanged.
- Ctrl-C during a barrier cancels remaining injected keys and is consumed, while
  buffered key, paste, and mouse events then run in order and an already
  accepted plugin command continues. Ctrl-C's effect does not depend on the
  barrier timing.
- Queued key, paste, and mouse events survive completion, failure, and Ctrl-C
  and then run in order; only interactive UI handoff discards them.
- Command failure stops all remaining keys in both a macro and a `keys.send`
  sequence. Cover a guest error result, a pre-dispatch rejection, a denied
  command, queue expiry, transport failure, and plugin stop or disable, with a
  visible failure message. Once Surround exists, "no matching pair" returns an
  error and stops the following keys.
- Mapping timeout does not expire between keys of a macro or `keys.send`
  sequence that pauses at a barrier.
- Nested macros, nested `keys.send` sequences, counted macros, and each
  recursion limit keep their order and bounds. A quit or synchronous error from
  an injected key stops the sequence.
- A successful tracked command removes only its own ticket. An unrelated timer
  command does not hold the barrier.
- Macros and `keys.send` sequences containing only built-in actions retain
  single-batch behavior and do not draw per key.

These tests are part of the implementation, not this proposal.

## Settled policies

1. Opening interactive plugin UI stops remaining synthetic input, discards
   queued real input, and shows a visible static message. The UI stays open for
   the user.
2. From real input, only Ctrl-C cancels a synthetic sequence. Other real key,
   paste, and mouse events are buffered and processed after the sequence rather
   than interrupting it, or are discarded on interactive UI handoff. Resize
   stays immediate.
3. A failed or dropped plugin command stops remaining synthetic keys. Surround
   command failures, including no matching pair, return errors instead of a
   successful return after `ui.message`.
4. The ordering scope is commands accepted directly while dispatching an
   injected key, not timer, autocmd, or job work they trigger.
5. Typed keys remain outside the barrier as the known limitation above.
