# Keybinding registry phase 1 characterization

This note records the phase 1 audit and the behavior changes that later phases
intend to make. It complements
[Keybinding registry](keybinding-registry.md) and
[Keybinding registry semantics](keybinding-registry-semantics.md).

## Leader action audit

Every built-in leader command targets a built-in command whose handler is
`CommandHandler::Action`. `App::dispatch_command_id` dispatches that handler
through `App::dispatch_action`, the same path used by the current built-in
leader dispatch. The conversion therefore does not change handler behavior for
visual selection, counts, or registers by itself.

`Action::Format` has two command names, `edit.format` and `lsp.format`. Both
have the same action and description. Use `edit.format` as the canonical
built-in leader target and leave `lsp.format` available separately.

| Path | Action | Command | Visual | Leader label | Command description |
| --- | --- | --- | --- | --- | --- |
| `c a` | `CodeAction` | `lsp.code_action` | yes | code actions | show the code actions |
| `c f` | `Format` | `edit.format` | yes | format buffer | format the buffer |
| `d d` | `ShowDiagnostic` | `diagnostic.show` | no | show diagnostic at cursor | show the diagnostic |
| `d n` | `DiagnosticNext` | `diagnostic.next` | no | next diagnostic | move to the next diagnostic |
| `d p` | `DiagnosticPrev` | `diagnostic.previous` | no | previous diagnostic | move to the previous diagnostic |
| `d l` | `QuickfixOpen` | `quickfix.open` | no | open diagnostics list | open the quickfix list |
| `e e` | `ToggleExplorer` | `explorer.toggle` | no | toggle explorer | toggle the explorer |
| `e f` | `FocusExplorer` | `explorer.focus` | no | focus explorer | focus the explorer |
| `e r` | `RevealInExplorer` | `explorer.reveal` | no | reveal current file | reveal the current file |
| `e -` | `OpenParentDirectory` | `explorer.parent` | no | open parent directory | open the parent directory |
| `f f`, alias `f p` | `OpenFilePicker` | `picker.files` | yes | project files | open the file picker |
| `f k` | `OpenBufferPicker` | `picker.buffers` | yes | open buffers | open the buffer picker |
| `f r` | `OpenReplacePicker` | `picker.replace` | yes | search and replace | open the replace picker |
| `f s` | `OpenGrepPicker` | `picker.grep` | yes | live grep | open live grep |
| `f w` | `OpenGrepWordPicker` | `picker.grep_word` | yes | grep current word | grep the word under the cursor |
| `r n` | `Rename` | `lsp.rename` | no | rename symbol | rename the symbol |
| `s s` | `OpenDocumentSymbols` | `picker.symbols` | no | document symbols | open document symbols |
| `s w` | `OpenWorkspaceSymbols` | `picker.workspace_symbols` | no | workspace symbols | open workspace symbols |
| `t c` | `TaskCancel` | `task.cancel` | no | cancel task | cancel the task |
| `t l` | `TaskList` | `task.list` | no | list tasks | list the tasks |
| `t o` | `TaskOutput` | `task.output` | no | show task output | show the task output |
| `t q` | `QuickfixOpen` | `quickfix.open` | no | open quickfix list | open the quickfix list |
| `t r` | `TaskRerun` | `task.rerun` | no | rerun task | rerun the last task |
| `t t` | `ToggleTerminal` | `terminal.toggle` | no | toggle terminal | toggle the terminal |
| `v d` | `GitDiff` | `git.diff` | no | show buffer diff | show the buffer diff |
| `v p` | `GitPreviewHunk` | `git.preview_hunk` | no | preview hunk | preview the hunk |
| `v s` | `GitStageHunk` | `git.stage_hunk` | no | stage hunk | stage the hunk |
| `v S` | `GitStageBuffer` | `git.stage_buffer` | no | stage buffer | stage the buffer |
| `v u` | `GitUndoStage` | `git.undo_stage` | no | unstage hunk | unstage the hunk |
| `v n` | `GitConflictNext` | `git.next_conflict` | no | next conflict | move to the next conflict |
| `v N` | `GitConflictPrev` | `git.previous_conflict` | no | previous conflict | move to the previous conflict |
| `v o` | `GitConflictOurs` | `git.take_ours` | no | take ours | resolve the conflict with ours |
| `v t` | `GitConflictTheirs` | `git.take_theirs` | no | take theirs | resolve the conflict with theirs |
| `v b` | `GitConflictBoth` | `git.take_both` | no | take both | resolve the conflict with both sides |

Audit findings:

- There are 34 commands and 35 leader sequences. The only leader alias is find
  `f/p`; none of the target commands has a command alias. The default layer
  must register both sequences with the same alias grouping and label.
- Only groups `c` and `f` are available in visual mode. Their commands use the
  same handlers through the command path, and the handler reads the active
  visual range or selection before applying anything. The registry cutover
  must preserve visual mode and selection until that handler runs.
- 33 of the 34 leader labels differ from their command descriptions. Phase 2
  must preserve the leader labels through binding descriptions or group
  metadata. Falling back only to command descriptions would change almost
  every built-in helper row.
- All leader targets are app-level actions rather than engine actions handled
  by `Editor::apply`. They do not consume or clear a pending count or register,
  so a later engine motion consumes it. Routing through a command does not
  change this because the command dispatches the same action.
- A pending Vim count keeps `VimKeymap::has_pending()` true, so the next key
  goes to Vim before `KeymapResolver` runs. A configured mapping overriding a
  built-in leader sequence is therefore ignored after a count. Pending registers
  do reach the resolver, but no-op commands leave them pending. Phase 3 buffers
  modifiers, routes the next key through the registry, and clears modifiers on
  every command exit.
- No built-in leader conversion changes handler behavior, so no conversion
  specific regression is needed. Existing helper tests plus the modifier
  characterization tests below cover the conversion invariants.

The #515 macro replay gate is already implemented on this branch. Permanent
macro and `keys.send` regressions live in
`crates/kawi/src/app/plugin/tests/wasm_ordering/ordering.rs` and cover plugin
leader commands followed by `w`.

## Characterization coverage

Existing tests already cover alias and plugin shadowing, timeout at root,
group, and exact nodes, native guide hints, insert mappings, and configured
map command modifiers. Phase 1 adds the remaining gaps:

- Snapshot rows for every built-in leader group, including the visual code
  group.
- Unmapping a user binding reveals the built-in command; reloading keymaps
  after removing a user binding restores a shadowed plugin default.
- Removing a plugin clears its pending helper rows and restores a built-in
  alias row that it shadowed.
- Native operator argument hints and consumption, native target keys after
  `f`, and literal leader keys in insert mode.
- Current pending count and register behavior around leader sequences and
  commands, including a configured leader mapping ignored behind a count and
  modifiers surviving no-op dispatch.

## Intentional behavior changes to mark before cutover

The current tests listed here assert behavior that phase 3 replaces. They are
characterization tests, not accidental regressions.

- User bindings appear in the helper. Current pending group rows come from
  static built-ins plus plugins only; `resolver_pending_group_shows_the_group_menu`
  keeps a user mapping hidden. Phase 3 shows effective user rows.
- Labels reflect the effective binding. Built-in helper labels stay static
  when a user mapping shadows them, while plugin labels already win through
  merge. Phase 3 computes labels from the effective binding.
- Exact prefix collisions use layer order instead of rejection.
  `rejects_runtime_keymap_collisions` and manifest exact collision tests
  currently reject or skip; phase 3 accepts the higher layer and records the
  masked lower entry.
- Overlapping prefixes wait for timeout instead of rejection.
  `rejects_runtime_keymaps_that_shadow_a_user_prefix`,
  `rejects_runtime_keymaps_that_extend_a_user_prefix`,
  `skips_manifest_keybindings_that_shadow_a_user_prefix`, and
  `user_prefix_wins_when_keymaps_reload` assert current conflict rejection.
  Phase 3 keeps both declarations and resolves by key sequence and timeout.
- Leader mismatches follow the new rules. Unknown built-in keys already clear
  the menu, but resolver leader mismatches currently replay fallback keys.
  Phase 3 clears incomplete leader state, consumes the mismatching key, and
  never replays a cancelled leader sequence. Exact-plus-longer mismatches run
  the exact command and consume the key.
- Unmapping a higher exact binding reveals the lower layered declaration.
  Reload already restores plugin defaults; direct `nunmap` does not restore a
  shadowed plugin entry today.
- Input modifiers clear on every command exit.
  `leader_picker_leaves_pending_count_for_the_next_motion`,
  `leader_picker_leaves_pending_register_for_the_next_yank`, and
  `noop_mapping_leaves_pending_register_for_the_next_yank` record the current
  leak. `count_before_configured_leader_mapping_uses_builtin_command` records
  the resolver bypass while a count is pending. Phase 3 buffers and routes
  modifiers through the registry and clears them on success, no-op, and error.
