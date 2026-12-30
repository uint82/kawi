# Generic operator-pending targets

Status: Proposed, 2026-12-31. Design proposal for R4.6 in
`docs/design/rust-sdk-roadmap.md`. It defines a generic host mechanism for
plugin operators and target selection, changes no WIT, SDK, or runtime behavior
during the forcing wave, and is reviewed at the forcing-wave go/no-go.

## Context and Problem Statement

Surround adds delimiters around a lexical word in normal mode or a linear
visual selection. It cannot accept a Vim motion or text object such as `iw`,
`a(`, or `ip`, has no operator form such as `ys{motion}`, hard-codes its
normal-mode word, and binds complete key chords or command-line delimiters.

The keybinding registry resolves complete sequences to commands and leaves
operator-pending keys to native Vim, which owns counts, motions, and text
objects. The plugin contract cannot hand a plugin a range from that grammar.
WIT exposes normal, insert, and visual keymaps, reads, edits, and cursor or
selection control, but no pending-key-sequence, text-object, or target-prompt
API. R4.6 records this as a major finding; a generic proposal is required
before go/no-go so the decision does not depend on a surround-specific helper.

## Goals

- Let a plugin command act as an operator over a native target: motion, text
  object, and effective count.
- Keep native Vim grammar authoritative; the keybinding registry does not
  intercept keys while an operator is pending.
- Reuse command and keymap registries for identity, descriptions, precedence,
  conflicts, labels, and timeout behavior.
- Capture the target synchronously, then invoke the plugin asynchronously with
  an immutable snapshot.
- Leave edits, restoration, and undo boundaries to the plugin through existing
  revision-checked edit and control calls.
- Gate registration and target delivery with a capability, and remove
  host-owned state on stop, disable, reload, unregister, or revocation.
- Serve surround, comment operators, and future operators without
  plugin-specific host functions.

## Non-goals

- Moving motions, operators, text objects, or visual grammar out of Vim.
- Pending key capture, plugin-defined motions or text objects, and
  operator-pending mappings in the first revision.
- Blockwise targets in the first revision. The selection contract collapses
  visual submodes and cannot represent a block rectangle (R4.1, R4.2), so
  blockwise targets are rejected without invoking the plugin.
- Register selection, yank or put integration, and dot repeat. Counts are
  passed; register selection is discarded.
- Async target providers or a target-prompt UI.
- Atomic edit-plus-restore, grouped undo, or host-owned restoration; current
  partial-failure rules remain.
- Changing built-in operator behavior or adding a new keymap mode.

## What other editors do

Vim separates operator grammar from action. A mapping sets `'operatorfunc'`
and invokes `g@`; Vim resolves the next motion or text object and calls the
function with `"char"`, `"line"`, or `"block"`, exposing the range through `'[`
and `']`. Expression mappings capture count and register before the operator
starts. `:omap` separately lets a mapping define a motion or text object for any
pending operator. The `g@` callback is synchronous, so an asynchronous provider
cannot resolve a range after it returns without blocking or a separate callback
design. Kawi plugins are asynchronous, so capture must happen synchronously and
execution afterward.

Zed's Vim mode exposes an operator-pending context (`vim_mode == operator`),
built-in text objects, and keybindings that choose actions in that context.
Language extensions add Tree-sitter `textobjects.scm` queries for Vim mode, but
the extension API has no generic plugin operator receiving a resolved range. An
operator context alone would force a plugin to reimplement resolution or bind
built-in actions it cannot observe.

## Options considered

| Option | What it provides | Decision |
| --- | --- | --- |
| Custom operators over native targets | Plugin registers an operator; Vim resolves the next motion or text object into a structured target | Chosen |
| Pending key sequence capture | Plugin receives raw keys and parses its own targets and delimiter input | Rejected |
| Target prompt API | Host opens a prompt or selection UI so the user chooses a target | Rejected as the operator mechanism |
| Operator-pending context only | Plugin can bind actions while pending but receives no range | Rejected as insufficient |
| Surround-specific target command | Host exposes a word or surround helper for this plugin | Rejected by forcing-wave rules |

Pending key capture duplicates Vim grammar in every plugin, conflicts with the
rule that native operator-pending keys stay in Vim, and complicates
cancellation, timeout, guides, and async ordering. A target prompt is useful
for explicit selection but is not inline operator grammar and would not make
`ysiw` or `gc{motion}` work. A context-only binding leaves the range unsolved;
a surround-specific helper violates the forcing-wave rule to expose general
mechanisms rather than finished features.

## Decision

Adopt custom operators over native targets. A plugin registers an existing
runtime command as an operator. A normal-mode binding to that command enters
operator-pending state; the next native motion or text object resolves a
target; the host invokes the plugin callback once with it. A visual-mode
binding invokes the callback immediately with the current selection as target.

The host does not expose pending keys to the keymap registry, parse motions
itself, or add a surround-specific function. Target resolution shares motion
and text-object boundary computation with built-in operators. The plugin reads
text, edits at the target revision, and restores cursor or selection.

Plugin-defined motions and text objects are a later extension needing a
range-returning operator-pending binding, a different contract from an operator
action receiving a target. They are not required for R4.6 or the first consumer.

## Proposed contract

The contract adds capability `editor.operators`, target types in `types`, and
one callback; exact WIT names may change during implementation.

```wit
enum target-kind {
  character,
  line,
}

record operator-target {
  buffer: u64,
  revision: u64,
  start: position,
  end: position,
  kind: target-kind,
  count: u32,
  origin-cursor: position,
}

interface editor-operators {
  use types.{error};

  register: func(command: string) -> result<_, error>;
  unregister: func(command: string) -> result<_, error>;
  list-registered: func() -> result<list<string>, error>;
}
```

The exported lifecycle adds a separate callback:

```wit
invoke-operator: async func(command: string, target: operator-target) -> result<argument, error>;
```

A separate callback keeps the target out of `argument` (used by commands,
variables, and configuration). The command id remains the operator identity, so
titles, descriptions, and keymap labels need no second registration surface.

### Target fields and range rules

- `buffer` and `revision` identify the snapshot used to resolve the target; the
  plugin passes both to `apply-edit`, and the host rejects stale revisions and
  never re-resolves.
- `start` is inclusive and `end` is exclusive, in document order, using the
  existing `position` type and UTF-8 byte columns.
- `kind` is `character` or `line`. A characterwise target is the exact native
  motion or text-object span, with inclusive motions extended to their final
  scalar. A linewise target starts at column zero of the first line and ends at
  the end of the last line, excluding that final line ending; intermediate
  line endings are included. An empty linewise target starts and ends at column
  zero of its line.
- `count` is the effective count native Vim applies, or zero when none was
  typed; it includes counts before the operator and target, and the range
  already reflects it.
- `origin-cursor` is the cursor when the operator was invoked, before target
  keys were typed. In visual mode it is the cursor when the binding fired. It
  lets the plugin restore the user's position without depending on the cursor
  left by target resolution.
- The target holds no text; `editor.read` and `editor.write` still gate reads and edits.

### Registration and keymaps

`editor-operators.register` marks a plugin-owned runtime command as an
operator. Registering an unknown, foreign, or already registered command is an
error; unregistering an unknown command is an error. Stopping, disabling, or
reloading the plugin removes its commands, keymaps, and operator registrations;
unregistering the command also removes its operator registration.

Keymaps need no new mode or syntax. A normal-mode binding to an operator
command enters operator-pending state instead of invoking immediately; a
visual-mode binding invokes the callback with the current selection as target.
An insert-mode binding or command-line invocation remains ordinary and receives
no target.

The keybinding registry keeps precedence, conflict, hold, timeout, and helper
rules. A normal binding resolves to the operator command first; only then does
native pending input begin. Counts travel into the operator; register selection
is cleared and not delivered in this revision.

Visual-mode invocation maps ordinary visual to `character`, visual-line to
`line`, and visual-block to a rejection. The kind comes from the editor's
actual mode; the plugin state rule still reports all visual modes as `visual`.

### Resolution, pending state, and lifecycle

A normal-mode operator starts one editor-wide pending session. While pending,
keys go to native Vim grammar and the keybinding registry does not resolve or
intercept them. Resolution computes a target from the current buffer, cursor,
count, and next native motion or text object without editing, moving the
cursor, changing selection, or changing mode. The host captures the target and
clears pending before invoking the plugin callback asynchronously; the command
callback is not called.

A visual-mode operator has no pending session; it captures the current
selection as target and invokes the callback once.

Pending state is canceled by native cancel input such as Escape or Ctrl-C, an
invalid or unsupported target, mode, active buffer, window, or focus change,
plugin stop, disable, or reload, capability revocation, or command or operator
unregistration. There is no extra timeout beyond native Vim input handling.
Cancellation never invokes the plugin or edits the buffer.

A blockwise target or visual-block selection is rejected with a visible host
error and no invocation. A motion or text object native Vim cannot resolve
follows native cancel or error behavior without invoking the plugin.

### Edits, failures, and ordering

The host performs no edit and no cursor or selection restoration. The plugin
uses the target snapshot, reads only what it needs, applies edits with
`apply-edit` at the target revision, and restores cursor or selection with
existing control calls. One `apply-edit` keeps the current one-undo-entry
behavior. A stale revision fails in the edit call; the plugin reports a short
error and does not rebuild from newer text. A restore failure after a
successful edit retains the current partial-failure rules (R4.7).

Operator callback failures use the existing command error path: one message, no
host rollback, and the remaining keys of a macro or `keys.send` sequence stop.
A target resolution that invokes a plugin during synthetic input joins the
existing per-key command barrier, so a macro or `keys.send` waits before the
next injected key. Ordinary typed input stays non-blocking; a plugin must rely
on the revision check if later input overtakes its work.

If `editor.operators` is denied, registration fails and no operator is created.
If the capability is revoked, pending state is canceled and operator
registrations are removed; a keymap that pointed to the command resolves to an
ordinary invocation with no target, which the plugin must reject or handle. No
operator registration grants read, write, or control permissions.

The target is a fixed-size record with no buffer snapshot, process, timer, or
overlay resource. Registration is bounded by the existing command limit, one
operator per command.

## Consequences

- Surround can later offer `ys` with `iw`, `a(`, and `ip` through one operator
  command, while keeping its fixed chords and command-line delimiter arguments.
  Comment and other range operators can share the mechanism.
- Native Vim remains the only owner of counts, motions, text objects, and
  cancellation. Command metadata, keymap precedence, helper labels, and
  capability denial patterns are reused.
- The main cost is factoring target range computation out of built-in operator
  application so plugin and built-in operators share boundaries. This is a
  core editor change, not a callback wrapper.
- A contract revision and SDK update are required; experimental binaries are
  rebuilt or rejected by the existing version rule.
- Plugin authors still own edits, restoration, stale-revision handling, and
  errors. Typed input can overtake an asynchronous operator invocation, as it
  can overtake a plugin command today.
- Blockwise targets, plugin-defined motions and text objects, register
  integration, dot repeat, and async target providers wait for separate
  proposals.

## Confirmation

This proposal is ready for forcing-wave go/no-go when the decision, scope, and
consequences are accepted. No implementation is required in the forcing wave.
The first implementation slice must prove:

- registration, listing, unregistration, duplicate and foreign-command
  rejection, capability denial, revocation, stop, disable, reload, and cleanup;
- normal-mode targets for characterwise and linewise motions, text objects,
  counts, inclusive motions, multiline spans, empty targets, and multibyte
  text, with ranges matching built-in operator boundaries;
- visual characterwise and linewise targets, visual-block rejection, and no
  host mutation before the callback;
- cancellation by Escape, Ctrl-C, invalid input, mode change, buffer or window
  change, focus change, plugin stop, and capability revocation, with no plugin
  invocation and no edit;
- origin cursor, count, revision, stale edit rejection, one-edit undo
  behavior, restore failure reporting, and callback error propagation;
- macro and `keys.send` ordering through the existing synthetic input barrier,
  including stopping remaining keys after a failed operator command;
- no buffer copy or new persistent resource, and operator keypress latency
  within existing forcing-wave limits;
- one real consumer proving a motion target, a text-object target, a linewise
  target, and a count through a single operator command. Updating Surround or
  adding a small proof plugin is sufficient; no surround-specific host API may
  be introduced.

## References

- Vim operator mapping: <https://vimhelp.org/map.txt.html#map-operator>
- Vim operator-pending mappings: <https://vimhelp.org/map.txt.html#omap-info>
- Neovim key mapping: <https://neovim.io/doc/user/map.html#map-operator>
- Zed Vim mode: <https://zed.dev/docs/vim>
- Zed text-object queries: <https://zed.dev/docs/extensions/languages#text-objects>
- Keymap ownership: `docs/design/keybinding-registry.md`, `docs/design/keybinding-registry-semantics.md`
- Surround and R4.6 context: `docs/design/plugin-surround.md`, `docs/design/rust-sdk-roadmap.md`
