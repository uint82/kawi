# Unified keybinding registry

Status: Proposed, 2026-12-29.

## Problem

Kawi has two key dispatch paths.

- `KeymapResolver` stores user and plugin command bindings in one flat list.
  It resolves command sequences and owns their timeout.
- `VimKeymap` owns built-in leader commands and native Vim grammar. Its
  `LeaderGroup` tables dispatch through `Action`, while the helper reads a
  second set of labels from `vim/guide`.

The `BindingSource::Default` placeholder exists, but built-in commands never
enter the resolver. This forces several special cases:

- `app/keyguide.rs` splits pending state into `PendingLeader::BuiltIn` and
  `PendingLeader::Resolver`.
- The leader overlay and keyguide scan plugin bindings, fetch static leader or
  guide rows, and reconcile the two in `keymenu/merge.rs`.
- The mapping timeout suppresses every incomplete resolver leader prefix
  through `leader_prefix_is_incomplete`. That fixed plugin hints disappearing
  at timeout, but it can also keep an exact built-in command from timing out
  when a plugin extends its sequence.
- Shadowing, alias replacement, and removal depend on which table produced a
  row. A plugin can overwrite a flat binding entry, leaving the built-in entry
  unrecoverable when the plugin is removed.

The helper is therefore not a read model of the active keymap. It reconstructs
one from separate dispatch and hint tables.

## Goals

- Store default, plugin, and user bindings in layers and resolve one effective
  keymap.
- Use that effective map for dispatch, pending state, timeout, shadowing,
  removal, and helper candidates.
- Move built-in leader commands and leader menu groups into the registry,
  targeting `CommandId` instead of returning `Action`.
- Remove leader-specific pending state, timeout checks, and row merging.
- Keep native Vim grammar in `VimKeymap` and treat it as a bounded fallback,
  not as another configurable binding source.

## Non-goals

- Moving motions, operators, counts, registers, text objects, or visual
  grammar into the registry.
- Evaluating `when` expressions, changing `keymaps.toml`, adding recursive
  remaps, or making command, search, prompt, and terminal modes remappable.
- Changing helper layout, delay, or `:map` output for built-in defaults.

## What other editors do

VS Code stores keybinding rules with a command, keys, context, and source.
Rules have source precedence and a resolver chooses the matching rule once;
command dispatch and keybinding UI read the same resolved rules. Zed documents
key context precedence and exposes possible next bindings from the active key
context for hint UIs while actions resolve through the same keymap. Neovim
which-key discovers mappings from the actual mapping tables instead of a
parallel hand-maintained list.

Adopt the same shape here: layered declarations feed one effective index, and
the helper queries that index. Do not copy VS Code's `when` expression engine
or rule ordering wholesale. Kawi has fixed contexts, command IDs, and no
expression evaluator.

References:

- VS Code resolver:
  <https://github.com/microsoft/vscode/blob/main/src/vs/platform/keybinding/common/keybindingResolver.ts>
- VS Code keybinding issues and precedence notes:
  <https://github.com/microsoft/vscode/wiki/Keybinding-Issues>
- Zed key bindings:
  <https://zed.dev/docs/key-bindings>
- which-key:
  <https://github.com/folke/which-key.nvim>

## Model

Each fact has one owner:

- `CommandRegistry`: command identity, names, descriptions, and handlers.
- `KeymapRegistry`: binding layers, leader group metadata, conflict rules, and
  the cached effective index.
- `KeymapResolver`: current pending sequence, start time, timeout policy, and
  input outcomes.
- `VimKeymap`: native grammar actions and native continuation hints.
- `KeyGuide`: the helper read model and presentation cache.

A binding keeps the existing shape: command, mode, concrete key sequence, args,
`when`, description, and source. Extend it with prefix metadata where needed
for menu rows and timeout policy. Sources form independent layers:

- `Default`: built-in leader bindings and group prefixes.
- `Plugin`: manifest and runtime bindings, owned by a plugin name.
- `User`: `keymaps.toml` and `:nmap`/`:imap`/`:vmap` bindings.

The registry never mutates one flat vector to apply a higher layer. Removing a
user override or stopping a plugin recomputes the effective map and reveals
the binding below it.

### Built-in definitions

Replace the static `leader.rs` tables with one declaration that produces both
default bindings and prefix metadata. Each command entry names its target
command, label, aliases, and whether the group supports visual mode. Each group
entry supplies its label and menu role. Resolve command names to `CommandId`
once after `CommandRegistry` construction.

Every leader command, alias, and visual variant becomes a `Default` binding.
The configured leader keys and group prefixes become prefix nodes. A test must
prove every declared target exists and resolves to the same command description
currently shown by the leader menu.

Changing leader keys rebuilds the default layer using the same `<leader>`
expansion helper as user mappings. Vim no longer stores or resolves leaders.

### Effective index

Build one index per registry revision:

- Exact lookup per mode and sequence, holding the winning binding and its
  source layer.
- Prefix nodes made from every active sequence, with labels and mode-specific
  group metadata.
- Candidate queries that return the effective next rows for a context and
  pending prefix.

Rebuild only when a layer or leader list changes. All pending validation,
dispatch, and helper queries use the same revisioned index.

## Precedence and shadowing

Exact conflicts use source priority: user over plugin over default. A plugin
cannot replace a user binding or another plugin's binding at the same mode and
sequence; replacing its own binding is allowed. Defaults exist only in the
default layer, so they remain available after overrides disappear.

User and plugin prefix rules keep their current contract. A plugin binding that
shares or extends a user prefix is still rejected. Default and higher-source
entries may overlap. An exact command and a longer sequence remain pending
until the mapping timeout, which runs the highest-priority exact command.
Plugin bindings may therefore extend a built-in leader command without
removing it.

Group metadata is a default-layer row label, not a command. An exact binding
on a group key supplies that key's label; otherwise the group label is used;
otherwise the shortest longer binding supplies the label. Built-in aliases are
individual bindings to the same command. The guide combines them as `f/p` only
while every key still points to the same target; a shadowed alias splits into
its own row.

`when` remains stored metadata and is not evaluated.

## Resolution and timeout

The resolver handles every key unless Vim already owns a native pending
sequence or a scheduled fallback is replaying keys into Vim. Pressing a leader
now starts a normal registry pending sequence.

Resolution keeps these outcomes: execute an exact binding, remain pending for
a longer sequence, pass through to Vim, or replay typed keys to Vim. Prefix
metadata supplies two policies that were previously hardcoded for leaders:

- Default leader roots and groups are hold nodes. While a hold node has no
  exact binding, it waits without a mapping timeout for the next key or for
  cancellation. If a user or plugin adds an exact binding on that node, the
  mapping timeout applies so the exact command can run.
- A sequence rooted at a configured leader consumes an unmatched continuation
  and clears pending state. It must not replay to Vim because Vim no longer
  owns leaders. Other unmatched prefixes keep the documented replay behavior,
  preserving counts, registers, and native Vim grammar.

The exact-plus-longer and exact-then-timeout rules stay unchanged. If a prefix
has no exact match and is not holding, timeout replays it to Vim. This removes
`leader_prefix_is_incomplete` and the special branch in `flush_mapping_timeout`.
`mapping_wait_timeout` asks the resolver for its next deadline from the current
effective node.

## Helper as a read model

The resolver exposes the pending context, sequence, and effective candidates.
`KeyGuide` builds rows from that one query instead of scanning bindings by
source. Description fallback stays: binding description, command description,
command name, then displayed sequence. Row ordering and alias grouping use one
comparator in the projection.

The guide shows the effective target for every visible sequence from every
source. This intentionally adds user bindings and replaces stale default labels
when a user mapping shadows a built-in command or plugin mapping. It is the
visible consequence of dispatcher and helper using one map. `:map` still lists
configured and runtime mappings, not default leader entries.

Native Vim hints remain a read-only guide provider because those sequences do
not target commands. When a registry prefix also exists in native Vim grammar,
registry candidates win on the same next key and native guide rows fill the
remaining keys. Leader-rooted prefixes suppress native hints. This is the only
remaining guide overlay and lives in one projection function.

Delete `PendingLeader`, the built-in guide branch, plugin-only hint scanning,
static leader row lookup, and `keymenu/merge.rs`. The guide cache key becomes
mode, prefix, and registry revision. Visibility delay and layout stay.

## Migration plan

Each phase lands separately and keeps the tree green.

### 1. Characterize current behavior

Add snapshot and integration tests for leader root and group rows, alias
shadowing, plugin shadowing, timeout at root, group, and exact nodes, unmap and
reload revealing lower layers, plugin removal, native operator guides, and
counts and registers. Mark the two intentional guide changes before coding:
user bindings appear, and row labels reflect the effective binding.

### 2. Add the registry and built-in definitions

Add `keymap/registry.rs` with layered storage, mutation methods, revisioning,
and the effective index. Split an `effective.rs` module if the file approaches
300 lines. Add built-in leader declarations under `keymap/defaults`, replacing
`leader.rs`; split group tables if the declaration file grows too large. Keep
`Binding` and add prefix metadata in a small module if needed.

Build and test this layer without wiring UI. Cover precedence, override removal,
aliases, multiple leaders, visual groups, candidate grouping, and every
built-in target.

### 3. Route resolution and dispatch through the registry

Create defaults after `CommandRegistry` construction. Wire `apply_keymaps`,
runtime mappings, plugin load, runtime plugin keymaps, and plugin removal to
layer operations. Make `KeymapResolver` validate against and resolve from the
registry. Remove leader fields and methods from `VimKeymap`, `vim/leader.rs`,
and the `Keymap` trait. Dispatch only resolved `CommandId` bindings; Vim only
handles native fallback actions.

Replace the leader timeout exception with prefix wait and mismatch policies.
Move input routing and timeout ownership in `app.rs` to the resolver result.
Keep synthetic input, `keys.send`, mode changes, and fallback replay behavior.

### 4. Project the helper from registry candidates

Change `app/keyguide.rs` to hold one pending view and build rows from registry
candidates plus the native guide adapter. Project `KeyRow` values in
`keymenu.rs`; remove source-specific row builders and `merge.rs`. Preserve
leader title, breadcrumb trimming, hint labels, empty-row hiding, and cache
invalidation after layer mutations.

### 5. Clean up and document

Remove obsolete `Keymap` leader methods and row helpers. Update
`docs/help/keymaps.md` and `docs/help/keybindings.md` for effective labels,
leader matching, hold prefixes, and timeout only where behavior differs. Keep
`:map` and `:commands` output contracts. Do not edit `CHANGELOG.md`.

## Tests

- Registry unit tests: exact priority, lower layers restored after removal,
  same-plugin replacement, cross-plugin and user conflicts, aliases, group
  labels, prefix overlap, revision changes clearing pending state, and
  deterministic candidates.
- Resolver tests: exact, exact plus longer, hold root and group, exact on a
  hold node, unmatched leader consumption, non-leader replay, mode changes,
  and timeout selection.
- App integration tests: every leader command and alias, visual filtering,
  custom and multiple leaders, plugin hints and dispatch before and after
  timeout, plugin unload exposing defaults, user override and reload, native
  counts, registers, operators, and input during insert mode.
- Helper tests: effective labels after shadowing, user rows, alias split,
  group plus plugin extension, native guide overlay, ordering, special chords,
  delay, and invalidation on mapping, plugin, and reload events.
- Existing tests must keep their behavior assertions unless they cover the two
  documented guide changes. Do not delete tests to simplify the migration.

## Risks and rejected alternatives

- Moving leaders out of Vim can change cancellation and custom-leader edge
  cases. The consume/replay policy and characterization tests are the guard.
- Replacing flat overwrite with layers is required so removal restores shadowed
  entries. Keeping a flat vector and metadata would fail unmap and unload.
- Migrating all Vim grammar is a larger rewrite of counts, registers, objects,
  and visual state. The native fallback boundary stays.
- A generic expression-driven resolver copied from VS Code adds an evaluator
  Kawi does not need. Source priority, prefixes, and explicit pending policies
  cover the current contract.

Acceptance is reached when built-in leader commands resolve through
`CommandRegistry`, no built-in timeout branch or leader pending type remains,
and the helper obtains every command row from the same registry revision used
by dispatch.
