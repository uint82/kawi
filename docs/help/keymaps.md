---
title = "Keymaps"
aliases = ["mappings", "custom-keys"]
related = ["keybindings", "configuration", "commands"]
---
# Keymaps

Kawi reads custom key mappings from `$XDG_CONFIG_HOME/kawi/keymaps.toml`, normally `~/.config/kawi/keymaps.toml`.

Mappings bind key sequences to command names. Commands have stable names such as `picker.files`, `edit.delete_line`, and `lsp.definition`. Run `:commands` to list every available command.

## Modes

Mappings live in three tables:

```toml
[normal]
"<leader>ff" = "picker.files"

[insert]
"jk" = "mode.normal"

[visual]
"<leader>fc" = "edit.comment"
```

Replace mode uses the `insert` table. Command mode and search mode are not remappable yet.

## Values

A mapping value is either a command name or a table:

```toml
[normal]
"gx" = "edit.delete_line"
"gX" = { command = "edit.delete_line", desc = "delete the line" }
```

Table fields:

- `command` is required and must be a known command name.
- `desc` overrides the command description in `:map` output.
- `args` passes command arguments. The `keys.send` command uses `args.keys`.
- `when` is accepted for future context predicates. Kawi currently stores it but does not evaluate it.

## SendKeystrokes

Use the `keys.send` command for key-to-key remaps. It feeds the given keys through the normal input pipeline, so it can invoke built-in grammar without recursive mappings.

```toml
[normal]
"Q" = { command = "keys.send", args = { keys = "gq" } }
```

Kawi limits injected sequences to 100 keys and 8 nested `keys.send` calls.

## Leader

`<leader>` expands to every configured leader key. The default leaders are Space and Backslash.

```toml
leader = ","
```

An array configures several leaders:

```toml
leader = [" ", "\\"]
```

A leader must be a single key. Pressing `<leader>` with no exact mapping opens the leader menu for that key. The menu lists active built-in, plugin, and user mappings under the prefix.

## Timeout

When typed keys are also a prefix of a longer mapping, Kawi decides when to act as follows:

```toml
timeout = 1000
```

The value is milliseconds and defaults to `1000`.

- A complete mapping with no longer extension runs immediately.
- A complete mapping with longer extensions waits for the next key. A key that continues a longer mapping keeps waiting. On timeout, or when the next key matches no extension, Kawi runs the complete mapping and consumes the key.
- An incomplete leader-rooted mapping holds with no timeout at the root, group, and intermediate levels, regardless of source. Wait for the next key or cancel. A key that matches no extension clears the pending sequence and is consumed, not replayed.
- Every other incomplete prefix uses the timeout. If it is still incomplete, Kawi replays the typed keys to the built-in keymap. Insert mappings never hold a leader sequence.

Pressing `Esc` cancels a pending sequence without running its mapping or replaying its keys. A longer timeout allows slower multi-key mappings. A shorter timeout resolves exact-prefix ambiguities sooner.

## Key notation

- Plain characters: `gg`, `gx`, `]d`
- Control: `<C-w>`
- Alt: `<M-x>`
- Shift: `<S-Tab>`
- Named keys: `<Esc>`, `<CR>`, `<Tab>`, `<BS>`, `<Del>`, `<Ins>`, `<Home>`, `<End>`, `<PageUp>`, `<PageDown>`, `<Up>`, `<Down>`, `<Left>`, `<Right>`, `<F1>` to `<F24>`
- Literals: `<Space>`, `<lt>`, `<gt>`, `<bar>`, `<bslash>`
- Leader: `<leader>`

Use `:nmap`, `:imap`, and `:vmap` for runtime mappings. Use `:nunmap`, `:iunmap`, and `:vunmap` to remove a runtime mapping. Unmapping a key without a runtime mapping reports `E31`. To disable a built-in key or a configured mapping, bind it to `none`.

## Introspection

- `:commands` lists command names, descriptions, and aliases.
- `:map` lists configured and runtime user and plugin mappings, not built-in leader defaults.
- `:map normal`, `:map insert`, and `:map visual` filter by mode.
- `:map reload` reloads `keymaps.toml` and replaces all runtime mappings with the file contents.

## Precedence

Kawi keeps mappings in layers: user mappings override plugin mappings, and plugin mappings override built-in leader defaults. A later declaration replaces an earlier one with the same owner, mode, and keys. Among plugins, load order is deterministic, so a later-loaded plugin wins an exact collision.

A prefix does not shadow another mapping. A mapping like `g` and a longer mapping like `gx` stay active together and follow the timeout rules. When no mapping is pending, a key that matches no mapping goes to the built-in keymap, so Vim operators, counts, registers, and native keys keep working. Counts and register prefixes are reserved and cannot start a mapping.

Removing a user mapping with `:nunmap` reveals the plugin or built-in binding it shadowed. Removing or disabling a plugin reveals the binding that plugin shadowed. `:map reload` replaces runtime mappings with the file contents while keeping plugin mappings.

Mappings are command-based and apply to every keymap preset. The preset controls the built-in keys; it does not filter user mappings.

## Conflicts and diagnostics

An exact collision masks the lower declaration. The masked mapping never runs, appears in key guidance, or reserves a prefix. A plugin shadowing a built-in or a user mapping shadowing a plugin or built-in is an expected override and does not warn.

When two plugins use the same exact mapping, the later-loaded plugin wins. Kawi reports a warning naming the shadowed plugin at plugin load or in `:plugin list` for runtime registrations. `kawi doctor` and `:health keymaps` report invalid keymaps such as unknown commands, invalid syntax, and reserved count or register prefixes. `kawi doctor` also checks plugin manifests for reserved prefixes. Collisions are not rejected.

## Limits

- Operator-pending, command, and search mappings are not supported.
- Picker, prompt, and terminal keys are not remappable yet.
- Mappings are command-only. Recursive Vim-style remaps are not supported.
- `when` predicates are reserved for a future release.
