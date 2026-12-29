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
  row. Registration scans the live flat list, so acceptance depends on load
  order and removal can lose the shadowed entry.

The helper is therefore not a read model of the active keymap. It reconstructs
one from separate dispatch and hint tables.

## Goals

- Store every default, plugin, and user declaration in layers and compute one
  effective keymap.
- Use that effective map for dispatch, pending state, timeout, shadowing,
  removal, conflict reporting, and helper candidates.
- Move built-in leader commands and leader menu groups into the registry,
  targeting `CommandId` instead of returning `Action`.
- Remove leader-specific pending state, timeout checks, and row merging.
- Keep native Vim grammar and native continuation hints in `VimKeymap`. Carry
  counts, registers, and visual selection through registry dispatch without
  making them configurable bindings.

## Non-goals

- Moving motions, operators, text objects, or visual grammar out of Vim.
  Counts and registers remain native syntax and editor state, carried as
  dispatch modifiers.
- Evaluating `when` expressions, changing `keymaps.toml`, adding recursive
  remaps, or making command, search, prompt, and terminal modes remappable.
- Changing helper layout or delay, `:map` output for built-in defaults, or
  adding a plugin manifest or WIT field for group labels.

## What other editors do

VS Code stores keybinding rules with a command, keys, context, and source.
Rules have source precedence and a resolver chooses the matching rule once;
dispatch and keybinding UI read the same resolved rules. Zed exposes possible
next bindings from the active key context for hint UIs while actions resolve
through the same keymap. Neovim which-key discovers mappings from the actual
mapping tables instead of a parallel hand-maintained list.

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
- `KeymapRegistry`: declarations, layered group labels, masking rules, and the
  cached effective index.
- `KeymapResolver`: pending sequence, pending modifiers, start time, timeout
  policy, and input outcomes.
- `VimKeymap`: native grammar actions, native continuation state and hints, and
  classification of keys Vim owns by syntax.
- `KeyGuide`: the helper read model and presentation cache.

### Declarations and layers

A binding declaration keeps the existing command, mode, sequence, args, `when`,
description, and source fields, and adds an owner:

- `Default`: built-in leader bindings and group prefixes, owned by `builtin`.
- `Plugin`: manifest and runtime bindings, owned by the declaring plugin.
- `User`: `keymaps.toml` and `:nmap`/`:imap`/`:vmap` bindings, owned by `user`.

Every declaration is stored. Replacing a binding of the same mode and sequence
within the same owner updates it. Different owners never overwrite one another;
the effective index decides whether each declaration is active or masked.
Removing a user override or stopping a plugin recomputes the index and reveals
the declarations below it.

Group labels are separate declarations keyed by mode, prefix, source, and
owner, so layering them now costs no WIT or manifest change. No plugin syntax
exposes labels yet.

### Built-in definitions

Replace the static `leader.rs` tables with one declaration that produces both
default bindings and prefix metadata. Each command entry names its target
command, label, aliases, and whether the group supports visual mode. Each group
entry supplies its label and menu role. Resolve command names to `CommandId`
once after `CommandRegistry` construction.

Every leader command, alias, and visual variant becomes a `Default` binding.
The configured leader keys and group prefixes become prefix nodes. A test must
prove every declared target exists, resolves to the right command behavior,
and keeps the description currently shown by the leader menu.

Changing leader keys rebuilds the default layer using the same `<leader>`
expansion helper as user mappings. Vim no longer stores or resolves leaders.

### Effective index

Build one index per registry revision:

- Exact lookup per mode and sequence, holding the active binding.
- Prefix nodes from active sequences, with bindings, labels, and the pending
  policy for the node.
- Masked entries, each with a reason and the owner or layer that masked it.
- Candidate queries returning active next rows for a context and prefix.

Sort declarations deterministically by source, owner, and sequence before
resolving, so insertion order cannot change the result. Rebuild only when a
declaration, group label, or leader list changes. Pending progression, timeout
checks, and helper queries read the cached index without rebuilding it.

Masking, hold and timeout policy, unmatched consumption, and count/register
ownership are specified in
[Keybinding registry semantics](keybinding-registry-semantics.md). Those rules
apply equally to every source and layer.

## Helper as a read model

The resolver exposes pending context, sequence, modifiers, and effective
candidates from one index revision. `KeyGuide` builds rows from that query
instead of scanning bindings by source. Description fallback stays: binding
description, command description, command name, then displayed sequence. Row
ordering and alias grouping use one comparator in the projection.

The guide shows the effective target for every active sequence from every
source. This intentionally adds user bindings and replaces stale default labels
when a mapping shadows a built-in or plugin command. `:map` still lists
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

Each phase lands separately and keeps the tree green. Three checks gate the
migration:

- Before phase 2, audit every leader `Action` to command conversion for visual
  selection, counts, registers, aliases, and descriptions. Add regression
  coverage where the command behavior differs from the current action.
- Add a macro replay regression for #515: a plugin leader command followed by
  `w` must finish before `w` runs, including through `keys.send`. The synthetic
  input barrier is defined in `docs/design/plugin-macro-input-ordering.md`.
- Before phase 3, run the ignored release
  `keymap_plugin_edit_latency_spike` test on the pre-change and cutover trees
  on the same machine. Record p99 results. Block cutover if the added p99
  regresses beyond baseline noise or exceeds `KEY_ADDED_LIMIT`.

### 1. Characterize current behavior

Add snapshot and integration tests for leader root and group rows, alias
shadowing, plugin shadowing, timeout at root, group, and exact nodes, unmap and
reload revealing lower layers, plugin removal, native operator guides, counts,
registers, insert text, and native argument keys. Mark the two intentional
guide changes before coding: user bindings appear, and row labels reflect the
effective binding.

### 2. Add the registry and built-in definitions

Add `keymap/registry.rs` with layered storage, mutation methods, revisioning,
masking diagnostics, and the effective index. Split modules under the 300-line
rule as they grow. Add built-in leader declarations under `keymap/defaults`,
replacing `leader.rs`. Keep `Binding` and add source ownership plus group
metadata in a small module if needed. Do not change WIT.

Build and test this layer without wiring UI. Cover every masking and
precedence rule, override and plugin removal, aliases, multiple leaders,
visual groups, layered labels, candidate grouping, and every built-in target.

### 3. Route dispatch and helper through the registry

Land resolver, dispatch, and helper cutover in one PR. There is no green
intermediate state where leader state is removed while the helper still reads
`PendingLeader`, and no temporary adapter.

Create defaults after `CommandRegistry` construction. Wire `apply_keymaps`,
runtime mappings, plugin load, runtime plugin keymaps, and plugin removal to
layer operations. Make `KeymapResolver` validate and resolve from the index,
apply hold and consumption policy, and carry input modifiers. Remove leader
fields and methods from `VimKeymap`, `vim/leader.rs`, and the `Keymap` trait.
Dispatch only resolved `CommandId` bindings; Vim handles native fallback.

At the same cutover, change `app/keyguide.rs` to hold one pending view and
build rows from registry candidates plus the native guide adapter. Project
`KeyRow` values in `keymenu.rs`; remove source-specific row builders and
`merge.rs`. Preserve leader title, breadcrumb trimming, hint labels, empty-row
hiding, cache invalidation, synthetic input, `keys.send`, and mode changes.

### 4. Clean up and document

Remove obsolete `Keymap` leader methods and row helpers. Update
`docs/help/keymaps.md` and `docs/help/keybindings.md` for effective labels,
hold prefixes, masking and diagnostics, and changed timeout behavior. Keep
`:map` and `:commands` output contracts. Do not edit `CHANGELOG.md`.

## Tests

- Registry tests: exact priority, multiple plugin exact masking, user prefix
  masking in both directions, plugin prefix masking, default/plugin extension,
  same-owner replacement and overlap, lower layers restored after removal,
  load-order independence, group label layering and conflicts, masked entries
  absent from dispatch and candidates, and revision changes clearing pending
  state.
- Resolver tests: root, group, and intermediate hold from every source, exact
  timeout on a hold node, unmatched leader consumption in normal and visual,
  insert replay without hold, non-leader replay, native argument ownership,
  modifiers carried into dispatch and cleared, timeout selection, mode changes,
  and deterministic candidates.
- App integration tests: every leader command and alias, visual selection,
  counts and registers, custom and multiple leaders, plugin hints and dispatch
  before and after timeout, plugin unload exposing defaults, user override and
  reload, native operators and find/replace, insert text, and macro and
  `keys.send` replay including the #515 ordering case.
- Helper tests: effective labels after shadowing, user rows, alias split, group
  plus plugin extension, native guide overlay, ordering, special chords, delay,
  and invalidation on mapping, plugin, and reload events.
- Existing tests keep their behavior assertions unless they cover the two
  documented guide changes. Do not delete tests to simplify the migration.

## Risks and rejected alternatives

- Masking replaces registration rejection and the helper loses its source
  tables. Diagnostics and characterization tests are the guard. A plugin call
  can now succeed while its binding is masked until the conflicting layer goes
  away.
- Moving leaders out of Vim can change cancellation and custom-leader edge
  cases, and carrying modifiers makes one pending owner responsible for
  clearing them. Hold, consume, and replay tests cover both boundaries.
- Replacing flat overwrite with layers is required so removal restores shadowed
  entries. Keeping a flat vector and metadata would fail unmap and unload.
- Migrating all Vim grammar is a larger rewrite of counts, registers, objects,
  and visual state. The native fallback boundary stays.
- A generic expression-driven resolver copied from VS Code adds an evaluator
  Kawi does not need. Source priority, prefixes, and explicit pending policies
  cover the current contract.

Acceptance is reached when built-in leader commands resolve through
`CommandRegistry`, no built-in timeout branch or leader pending type remains,
every active and masked declaration comes from one index revision, and the
helper and dispatch use that revision. The audit, macro ordering, and latency
gates must be recorded before accepting the cutover.
