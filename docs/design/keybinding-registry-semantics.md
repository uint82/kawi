# Keybinding registry resolution semantics

Status: Proposed, 2026-12-29.

Normative rules for the layered registry planned in
[Unified keybinding registry](keybinding-registry.md). The effective index is
the only source for both dispatch and helper candidates.

## Precedence and exact collisions

Store declarations in layers: defaults, plugins in registration order, then
user. A later declaration replaces an earlier one with the same owner, mode,
and sequence. A declaration in a higher layer, or a later one in the same layer
from another owner, wins an exact collision.

A masked declaration never dispatches, appears in helper candidates, or creates
a prefix node. Record its reason and the declaration that shadows it. Removing
the winner reveals the one below it.

Prefix relationships never mask. An exact declaration and a longer declaration
both stay active whether they belong to one owner or different owners. They
resolve through the timeout rules below.

Record every mask. Report an exact collision between different plugin owners
through plugin load warnings or the warning log for runtime registration. A
plugin shadowing a default and a user binding shadowing a lower declaration are
expected overrides and do not warn.
`when` remains stored metadata and is not evaluated.

## Group labels

Group labels are default metadata keyed by mode and prefix. Until a declaration
API exposes custom labels, there is no label layer or label conflict rule.

A prefix uses the active exact binding's label when one exists, otherwise its
declared group label, otherwise the label derived from the shortest active
longer binding. Normal description fallback still applies. Aliases are
individual bindings; the guide combines them as `f/p` only while every key
points to the same active target, and a shadowed alias splits into its own row.

## Resolution and timeout

A sequence is leader-rooted when it starts with a configured leader key. The
resolver handles normal and visual input unless Vim owns a native continuation
or a scheduled fallback is replaying keys. Resolution keeps these outcomes:
execute an exact binding, remain pending, pass through to Vim, or replay typed
keys to Vim. Mode changes and registry revisions clear pending sequence and
modifiers.

- An exact binding with no active longer extension executes immediately.
- An exact binding with active longer extensions uses the mapping timeout. A
  next key that continues a longer sequence advances to that node. Timeout runs
  the exact binding. A key that matches no extension runs the exact binding and
  is consumed.
- Every incomplete normal or visual leader-rooted prefix with no exact active
  binding holds without a timeout, at the root, groups, and intermediate nodes,
  for every source. Wait for the next key or cancellation. The reserved leader
  has no Vim fallback, so a timeout has no useful action. VS Code chord input
  and Zed pending input without a timeout follow the same idea.
- A key that matches no extension of a hold node clears pending and is
  consumed. It never replays to Vim.
- Cancellation clears a pending registry sequence without running a binding or
  replaying its keys.
- Other unmatched registry prefixes outside the leader namespace use the
  existing timeout and replay behavior. A node with an exact binding runs it by
  the rules above; a node without one replays typed keys to Vim. Insert mappings
  keep bounded prefix matching and replay unmatched keys as text. Insert mode
  never holds or consumes a leader sequence.

The timeout therefore has two cases: a node with an exact binding, and a
non-hold pending prefix with no exact binding that falls back to Vim. A hold
node exposes no deadline. `mapping_wait_timeout` asks the resolver for its next
deadline from the effective node; `leader_prefix_is_incomplete` and the
special branch in `flush_mapping_timeout` are removed.

### Input modifiers and native ownership

Counts, registers, and visual selection must survive dispatch without becoming
binding grammar. Vim still recognizes their syntax and native states:

- Count digits and register selection are modifiers. Buffering them does not
  make Vim own the next key or arm a timeout. If the next key starts a registry
  sequence, the modifiers travel with it. If the next key is native, replay the
  modifier keys and key to Vim as before.
- Vim applies a count typed before a mapping by prepending it to the mapped
  keys. Kawi maps sequences to commands, so it dispatches the buffered count
  and register to the resolved command once. This preserves current leader
  behavior without treating mapping targets as key text.
- Native key-argument states keep the next key in Vim. This includes
  operator-pending sequences, `f`/`F`/`t`/`T` targets, `r` replacement, marks,
  macro arguments, and insert `Ctrl-R`. Registry resolution never intercepts
  that key.
- Dispatch passes count, register, binding args, and visual selection to the
  command once. A command that does not support a modifier discards it. Clear
  modifiers on every exit, including command errors, cancellation, consumed
  leader input, and mode changes, so they never leak into a later command.
  Fallback replay restores original modifier keys before the replayed sequence.
- Insert mode always treats unmatched input as text and never holds it for
  leader resolution.
