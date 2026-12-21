---
title = "Troubleshooting"
aliases = ["problems"]
related = ["configuration", "lsp", "sessions"]
---
# Troubleshooting

## Run the doctor

Run `:health` to check configuration, keymaps, plugin keybindings, language servers, tasks, Git, sessions, and state directories without leaving the editor. Use `:health lsp` for language servers and `:lsp status` for the runtime server table.

Run `kawi doctor` to run the same checks from the command line. Use `:plugin list` and `:plugin logs` to diagnose plugins.

Use `kawi doctor --json` for a machine-readable report and `kawi doctor --strict` to fail on warnings. Inspect another project with `kawi doctor --path PATH`.

## macOS

Kawi checks the platform and process sandbox status in `kawi doctor`. The WebAssembly sandbox still applies to plugin code. `process.spawn` trusts the spawned program: macOS has no Landlock, so the program and its descendants run with your user permissions. Configured tasks started through `task.run` also run outside the plugin process sandbox. Install only trusted plugins. Text and file operations use the native `pbcopy`, `pbpaste`, and `~/.Trash` integrations.

Files deleted to `~/.Trash` cannot use Finder's Put Back because Kawi does not write a Finder origin record.

A release tarball is unsigned. If Gatekeeper blocks the binary, clear the quarantine attribute:

```sh
xattr -d com.apple.quarantine kawi
```

## A language server does not start

Check `~/.config/kawi/languages.toml`, then confirm the server command exists and the project root marker matches. Kawi includes built-in definitions for many languages; run `:lsp status` or `:health lsp` to see which configured servers are missing.

## A formatter does not run

Check the `formatter` table for the language in `~/.config/kawi/languages.toml`, then run `:health languages` to confirm the command is found in `PATH`. If the command is missing, Kawi falls back to the language server. See [Formatting](help:formatting) for configuration examples.

## Icons render as boxes

Kawi uses Nerd Fonts v3 glyphs for picker, explorer, directory, status line, and completion icons. Install a patched Nerd Font and select it in the terminal. To hide icons instead, run `:set noicons`.

## Configuration errors

Configuration warnings are reported at startup. Use `:set <option>?` to inspect a value and `:help option <name>` for its definition.

## Diagnostics look stale

Diagnostics update after the language server publishes new results. Run `:edit` to reload the buffer or restart the affected server.

## Files changed outside Kawi

Open files are watched through their parent directories. Clean buffers reload after external changes, while dirty buffers show `[changed]` and ask before overwriting. An open file renamed or moved within the same filesystem and a watched location retargets its buffer and preserves content, cursor, view, and dirty state. A deleted file or ambiguous move shows `[deleted]` and keeps the buffer open.

## Recovery

If Kawi exits unexpectedly, accept the recovery prompt on the next start. Recovery data lives in the XDG state directory.

## More help

Open [Configuration](help:configuration) or [Language servers](help:lsp).
