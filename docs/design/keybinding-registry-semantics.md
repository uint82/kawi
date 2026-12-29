# Keybinding registry resolution semantics

Status: Proposed, 2026-12-29.

Normative rules for the layered registry planned in
[Unified keybinding registry](keybinding-registry.md). The effective index is
the only source for both dispatch and helper candidates.

## Precedence and shadowing

Store conflicting declarations and compute masking in the effective index.
Masked entries never dispatch, appear in helper candidates, or create prefix
nodes. Surface their reasons through the existing diagnostic message path so a
plugin does not fail silently. Tables must not depend on registration order.

- Exact collisions use source priority: user over plugin over default. The
  lower exact entry is masked. If two plugin owners claim the same mode and
  sequence, both are masked and reported until one is removed.
- Any user binding declaration masks every lower-source binding whose sequence
  is equal to, extends, or is a prefix of it. No timeout race runs a lower
  entry under a user-owned prefix. Removing the user declaration reveals the
  lower tree.
- Default and plugin declarations may overlap otherwise. After exact
  collisions are masked, exact-plus-longer pairs use the mapping timeout.
  Plugin bindings may therefore extend a built-in leader command without
  removing it.
- Two plugin binding declarations with equal sequences or a proper-prefix
  overlap mask every participating plugin entry and report the owners. Sibling
  sequences such as `<leader>pa` and `<leader>pb` are not conflicts. Removing
  one plugin reveals the other's masked entries.
- Overlapping sequences declared by the same owner remain active and follow
  exact-plus-longer timeout behavior. Replacing the same sequence remains an
  update.

Group metadata follows the same user and plugin rules, but label conflicts
mask only labels, never bindings. An exact binding on a group key supplies that
key's label first. Otherwise use the winning layered group label, then the
shortest active longer binding. A conflicting plugin label falls back to the
lower winning label or derived binding label. Aliases are individual
bindings; the guide combines them as `f/p` only while every key points to the
same target, and a shadowed alias splits into its own row.

`when` remains stored metadata and is not evaluated.

## Resolution and timeout

A sequence is leader-rooted when it starts with a configured leader key. The
resolver handles normal and visual input unless Vim owns a native continuation
or a scheduled fallback is replaying keys. Resolution keeps these outcomes:
execute an exact binding, remain pending, pass through to Vim, or replay typed
keys to Vim. Mode changes and registry revisions clear pending sequence and
modifiers.

- Every incomplete normal or visual leader-rooted prefix with no exact active
  binding holds without a mapping timeout, whether declared by default, plugin,
  or user. This covers the root, groups, and intermediate nodes. Wait for the
  next key or cancellation.
- A node with an exact binding uses the mapping timeout. Exact-only executes
  immediately. Exact plus longer waits for the next key until the timeout runs
  the exact binding. Adding an exact binding on a former hold node therefore
  makes that node timed.
- In normal and visual modes, an unmatched continuation of any leader-rooted
  sequence consumes the sequence and clears pending state. It never replays to
  Vim.
- Other unmatched registry prefixes replay to Vim under the existing timeout
  and fallback behavior. Insert mappings keep bounded prefix matching and
  replay unmatched keys as text. Insert mode never holds or consumes a leader
  sequence.

The timeout therefore has two cases: a node with an exact binding, and a
non-hold pending prefix with no exact binding that falls back to Vim. A hold
node exposes no deadline. `mapping_wait_timeout` asks the resolver for its next
deadline from the effective node; `leader_prefix_is_incomplete` and the
special branch in `flush_mapping_timeout` are removed.

### Input modifiers and native ownership

Counts, registers, and visual selection must survive dispatch without becoming
binding grammar. Vim still recognizes their syntax and native states:

- Count digits and register selection are modifiers. Buffering them does not
  make Vim own the next key or arm a timeout. If the next key starts a
  registry sequence, the modifiers travel with it. If the next key is native,
  replay the modifier keys and key to Vim as before.
- Native key-argument states keep the next key in Vim. This includes
  operator-pending sequences, `f`/`F`/`t`/`T` targets, `r` replacement,
  marks, macro arguments, and insert `Ctrl-R`. Registry resolution never
  intercepts that key.
- Dispatch passes count, register, binding args, and visual selection to the
  command once. A command that does not support a modifier discards it; it
  must not leak into a later command. Cancellation, consumed leader input, and
  mode changes clear modifiers. Fallback replay restores original modifier
  keys before the replayed sequence.
- Insert mode always treats unmatched input as text and never holds it for
  leader resolution.
