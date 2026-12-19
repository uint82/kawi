---
title = "Diagnostics"
aliases = ["diagnostic"]
related = ["lsp", "configuration", "keybindings", "errors"]
---
# Diagnostics

Language server and plugin diagnostics appear as underlines, status counts, virtual text, and entries in the problems list. Messages use stable codes; run `:help errors` for the code reference. A plugin with `diagnostics.publish` publishes through `editor.set_diagnostics`, and Kawi labels the source with the plugin name. Gutter signs appear when the sign column is visible.

Plugin diagnostics are scoped to the publishing plugin and the current named buffer. Kawi rejects more than 1000 diagnostics per call, messages over 4096 bytes, codes over 256 bytes, stale buffers or revisions, and invalid positions. Publishing is limited to 20 calls per plugin per second. Kawi clears a plugin's diagnostics when the plugin stops, crashes, is disabled, restarts, or when the buffer closes.

## Keys

- `<leader> d d` show diagnostics on the cursor line
- In that popup, `1`-`9` jump to the numbered related location of the first diagnostic, and `o` opens its code documentation link
- `<leader> d n` next diagnostic
- `<leader> d p` previous diagnostic
- `<leader> d l` open the diagnostics list
- `]d` and `[d` next and previous diagnostic
- `]q` and `[q` next and previous quickfix entry

## Display

The sign column is always visible by default. Set `signcolumn` to `auto` to show it only when the buffer has signs, or `never` to hide it.

Diagnostic signs use Nerd Font glyphs: a times-circle for errors, an exclamation-triangle for warnings, an info-circle for information, and a lightbulb for hints. The terminal font must provide those glyphs.

Lines with LSP diagnostics fill the line number background with the diagnostic color. The number itself uses the theme background so it stays readable. Signs and virtual text use the same color at full strength.

Diagnostic underlines are curly by default. Set `diagnostic_underline` to `straight` for a plain underline.

Virtual text is enabled for all lines by default. Set `diagnostic_virtual_text` to `off`, `cursor_line`, or `all`.

Set `diagnostic_virtual_severity` to control the minimum severity shown in virtual text, underlines, and signs. The default is `hint`.

Diagnostic counts show errors and warnings in the status line. Set `diagnostic_counts` to `all` to include information and hints, and enable `diagnostic_workspace_counts` for an optional workspace total.

Deprecated ranges are struck through and unnecessary ranges are faded.
