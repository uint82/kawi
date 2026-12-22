# Picker preview scrolling

Status: proposed.

## Problem

The picker preview is rendered from `PreviewState`, but its first visible line is derived in the renderer from `focus_line` and the preview body height. There is no preview viewport state, so the preview can only follow the selected result. Wheel events over the preview rect are consumed and ignored by `handle_picker_mouse`.

A Neovim picker preview is a real window with its own view. The wheel over that window scrolls the preview viewport, not the result list, and changing the selected result rebuilds the preview at the new location. Kawi needs the same separation: a result-list viewport and a preview viewport that share input routing but not scroll state.

The current preview worker also returns only a bounded slice of lines around the focus line (`PREVIEW_CONTEXT_LINES = 1_000`). Scrolling must work for the whole previewable file without loading every line and syntax span up front.

## Neovim reference

Local and upstream sources used:

- Neovim `v0.12.6` docs: `'mousescroll'` defaults to `ver:3,hor:6`; mouse wheel input scrolls the window under the pointer (`scroll-mouse-wheel`). Floating windows are real windows with their own view.
- `telescope.nvim` `5063384`:
  - `lua/telescope/pickers.lua`: prompt, results, and preview are separate floats; the preview float is focusable, so it receives native window scrolling under the pointer.
  - `lua/telescope/actions/set.lua` and `lua/telescope/previewers/buffer_previewer.lua`: preview scrolling acts on the preview window through `scroll_fn` and `scroll_horizontal_fn`; the default buffer previewer runs `normal! <count><C-e>` or `<count><C-y>` inside the preview window.
  - `lua/telescope/actions/init.lua`: `mouse_click` hit-tests `picker.results_win` and `picker.preview_win` separately. Preview clicks are a separate action and are not coupled to result scrolling.
- `snacks.nvim` `ad9ede6`:
  - `lua/snacks/picker/core/list.lua`: the list intercepts `<ScrollWheelUp>` and `<ScrollWheelDown>` with `vim.on_key`, maps `vim.fn.getmousepos().winid` to a list window, and scrolls the list model. The hook is registered only for list windows.
  - `lua/snacks/picker/core/preview.lua` and `lua/snacks/picker/actions.lua`: preview is a separate `Snacks.win`; `preview_scroll_up` and `preview_scroll_down` call `picker.preview.win:scroll(true)` and `picker.preview.win:scroll(false)`. The preview window therefore keeps its own native view.
  - `lua/snacks/picker/core/preview.lua`: when the selected item changes, the preview buffer and location are updated; the preview view belongs to that item, not to the result list.

The useful behavior for Kawi is not Neovim's window tree. It is the ownership split: the pointer chooses which viewport receives the wheel, the preview owns its own top line, and a new selected result replaces the preview and resets its view.

## Mapping to Kawi

| Neovim concept | Kawi equivalent | Owner |
| --- | --- | --- |
| Preview window geometry | `PickerLayout.preview` | `kawi-tui::picker_layout` |
| Preview window view (`topline`, height) | `PreviewView { top, height }` | `kawi` preview state |
| Preview buffer content | `PreviewEntry { lines, first_line, total_lines, focus_line }` | `kawi` preview state |
| Wheel hit test on a window | `Rect::contains` on `layout.results` or `layout.preview` | `kawi` input layer |
| Wheel scrolling the preview | `wheel_delta` then `PreviewState::scroll_view` | `kawi` input layer and preview state |
| Preview window render | `PickerPreview.top_line` | `kawi` frame and `kawi-tui` renderer |
| New selected item resets preview | `PreviewState::schedule` resets the preview view | `kawi` preview state |

## Scope

In scope:

- Vertical mouse wheel scrolling over the preview rect for the main picker and the LSP symbol picker.
- Independent preview viewport state: absolute top line, height, clamping, focus-centered reset on a new preview target, and preservation while scrolling.
- Explicit preview top in the frame snapshot and renderer, with line numbers, syntax spans, focus highlight, and gutter aligned to the scrolled view.
- Height synchronization from the actual preview body height on open, resize, render, and mouse hit test, for both side-by-side and stacked layouts.
- Windowed preview refill near the edges of the loaded line slice, so scrolling reaches the whole previewable file while keeping preview loading bounded.

Out of scope:

- Keyboard preview scrolling. Neovim plugins expose keyboard actions, but Kawi's picker keys already serve query editing and selection. Adding new picker defaults is a separate keybinding decision.
- Horizontal preview scrolling and horizontal wheel input. The preview renderer still draws from column zero, matching the existing picker scope.
- Preview clicks, preview focus, and click-to-open. The preview remains a read-only, non-focusable pane; clicks over it stay no-ops while the picker modal consumes input.
- Result-list scrolling, selection behavior, preview target selection, plugin prompt/settings pickers, Git status picker, and other editor panels.
- Scrollbars, smooth scrolling, configurable wheel speed, and live file watching or preview reload on disk changes. Wheel speed keeps using `WHEEL_LINES` (3 lines), which matches Neovim's default vertical `mousescroll`.

Do not add dependencies, do not reuse `kawi_editor::Viewport` (it carries editor-specific horizontal scrolling and cursor rules), and do not put preview view state only in `PickerPreview` (the renderer is a read-only snapshot and cannot own input invariants).

## Preview view state

Add `PreviewView` in a new `crates/kawi/src/app/preview/view.rs` module, keeping `state.rs` under the module size limit. `PreviewState` owns it as a private `view` field.

`PreviewView` stores:

- `top: usize`: absolute, zero-based first visible document line.
- `height: usize`: preview body rows, excluding the preview title row.

Invariants after every mutation:

- If `total_lines == 0` or `height == 0`, `top == 0`.
- With content and a nonzero height, `top <= total_lines.saturating_sub(height)`.
- The visible range is contained in the currently loaded preview slice whenever possible. The renderer still guards a stale snapshot, but the state owns normal invariants.
- `top` is independent of the result selection, result list `top`, and `focus_line`.

Behavior:

- A new preview target clears the entry and resets the view. When the first content arrives, the view centers `focus_line` in the body: `focus_line.saturating_sub(height / 2)`, clamped to the file range. This preserves today's focus-centered preview.
- Changing `height` clamps `top`. A transition from hidden (`height == 0`) to visible centers the current focus line instead of showing an arbitrary old position.
- `scroll_view(delta)` adds the signed delta to `top`, clamps it to the file range and the loaded slice, and leaves the selected result untouched.
- Short files keep `top == 0`. Loading, error, and empty previews ignore scrolling.
- The focus line keeps its highlight whenever it is visible. Scrolling away hides the highlight without clearing `focus_line`; scrolling back shows it again.
- The same preview target preserves its view. A different target key, including the same file at a different focus line, resets the view.
- `preview_menu` passes `top_line: preview.top_line()` to `PickerPreview`. No scroll calculation belongs in the renderer.

Both picker modal types already use `PreviewState` (the main picker owns `App.picker_preview`, the symbol picker owns `SymbolSession.preview`), so they share this behavior.

## Preview line window and refill

The worker currently takes `focus_line`, returns lines from `focus_line - PREVIEW_CONTEXT_LINES` through `focus_line + PREVIEW_CONTEXT_LINES + 1`, and submits syntax for that slice. Keep the bounded slice.

Add a separate `anchor_line` to the preview request. The initial request uses `anchor_line = focus_line`, preserving current output. A refill request uses the visible viewport center, `top + height / 2`, clamped to the file. `focus_line` remains the original selection focus so the focus highlight stays correct even when it is outside the refilled slice.

`PreviewState` keeps the current target while it is active instead of consuming it on the first load. Initial scheduling keeps the existing 80 ms debounce and clears the entry. Refill scheduling does not clear the entry:

- After a preview scroll, if the viewport is within one body height of either loaded edge and the file continues in that direction, schedule a refill around the viewport center.
- While the refill is in flight, keep drawing the current loaded slice and clamp wheel movement to it. No blank rows are shown.
- When a refill result arrives, preserve `top`, replace the loaded slice and `first_line`, clear stale syntax spans, and submit syntax for the new slice. If the viewport is still outside the new slice, clamp and schedule another refill.
- Initial and refill requests share the existing request generation and response id checks. A stale result after a target change or a newer request is ignored.
- At the first and last file lines, no refill is requested. Refill errors follow the existing preview error path without discarding a readable current slice.

This keeps memory and syntax work bounded to the loaded window while allowing the preview to scroll through the full previewable file.

## Geometry and height synchronization

Extend `ActivePickerLayout` in `crates/kawi/src/app/picker/layout.rs` with `preview: Option<Rect>`, taken from the same `picker_layout::layout(picker_area, preview_enabled)` call that supplies `results`. Do not recompute preview geometry separately.

The preview body height is `rect.height.saturating_sub(1)` for the title row, or zero when the preview rect is absent or shorter than two rows. Extend the existing active-picker height synchronization helper to sync both viewports:

- Results height continues to update the list `PickerView`.
- Main picker preview height updates `App.picker_preview` when that state exists.
- Symbol picker preview height updates `SymbolSession.preview`.

Keep the existing sync points: before building the frame and before hit testing picker mouse input. Do not sync height in the renderer. If the preview state is created after a sync, its height starts at zero and the next sync centers the focus line when the body becomes visible.

When the layout hides the preview because the picker body is too small, its height becomes zero and the view resets. Showing it again centers the focus line.

## Mouse routing

Extend `PickerMouseAction` in `crates/kawi/src/app/picker/mouse.rs` to distinguish the target viewport:

- `Click(usize)` for a result row.
- `ScrollResults(isize)` for the result list.
- `ScrollPreview(isize)` for the preview pane.

`picker_mouse_action` takes the results rect and the optional preview rect. Hit-test results first, then preview:

- Left button down inside results keeps the existing click and double-click behavior.
- Vertical wheel inside results keeps the existing list scroll and selection clamp behavior.
- Vertical wheel inside preview returns `ScrollPreview` using `crate::mouse::wheel_delta`.
- Preview clicks, other buttons, horizontal wheel, drags, and events over prompt, footer, or outside the frame remain no-ops while the picker modal consumes them.

Main picker handling for `ScrollPreview` calls `self.picker_preview.as_mut().map(|preview| preview.scroll_view(delta))`. Symbol picker handling calls a small session method that forwards to `session.preview.scroll_view(delta)`. Neither path changes the selected row, result view, query, or preview target key, so no preview reschedule or search is triggered.

Use the freshly synchronized layout for every mouse event so a resize and a wheel event in the same input batch hit the correct preview rect.

## Rendering

Add `top_line: usize` to `PickerPreview` in `crates/kawi-tui/src/frame.rs`. `preview_menu` fills it from `PreviewState::top_line()`.

Update `crates/kawi-tui/src/render/picker/preview.rs`:

- Remove the focus-derived `preview_first_line` calculation. The first visible line is the explicit `top_line`.
- Convert the absolute top to an index in the loaded slice with `top_line.saturating_sub(first_line)`. Clamp at the slice boundary for stale or loading snapshots.
- Line numbers remain `first_line + slice_index + offset + 1`.
- Syntax highlighting and special-key drawing use the same absolute top line and loaded slice.
- The focus highlight is patched only when `focus_line` falls inside the visible body.
- Gutter width is based on `total_lines` so refills do not change the gutter width mid-scroll.
- Title, background handling, divider, and empty/loading behavior are unchanged.

The renderer stays a pure read of `PickerPreview`; it must not mutate preview state or compute selection-following scroll.

## Tests

Add focused tests near the code, with sentence names and one claim each.

`kawi` preview view and state tests:

- A new preview centers the focus line in the body.
- Scrolling down and up moves the preview top without changing the selected result.
- Scrolling clamps at the first and last file lines.
- Scrolling clamps at the loaded slice edge while a refill is pending.
- A short file keeps the top at zero.
- A hidden preview ignores scrolling; showing it again centers the focus line.
- Resizing the preview body clamps the top.
- A different preview target resets the view; the same target preserves it.
- Loading and error previews ignore scrolling.
- Scrolling near a loaded edge schedules a refill; scrolling at a file edge does not.
- A refill result preserves the top and replaces the loaded slice.
- A stale refill result after a target change is ignored.
- Syntax spans are cleared when a refill replaces the loaded slice.
- Worker requests use the focus line for the initial anchor and the viewport center for refills while keeping the original focus line.

`kawi-tui` rendering tests:

- An explicit preview top draws that document line first with matching line numbers.
- Syntax spans and the focus highlight align to the explicit top.
- The focus highlight is absent when the focus line is scrolled out of view.
- The gutter width stays stable when the loaded slice changes.

`kawi` app and mouse tests:

- The active picker layout exposes the preview rect and the preview body height.
- Wheel over the preview scrolls the preview without changing result selection or result view top.
- Wheel over the preview does not reschedule the preview target.
- Wheel over results still scrolls results and refreshes the preview for the new selection.
- A new selection after scrolling the preview resets the preview to the new focus line.
- Wheel over preview clamps at the top and bottom.
- Wheel over a loading, disabled, or absent preview is a no-op.
- Wheel over preview works in side-by-side and stacked layouts and after a resize.
- Symbol picker preview wheel scrolling leaves symbol selection and preview scheduling unchanged.
- Preview clicks and horizontal wheel input remain no-ops.
- Picker mouse events still never reach the explorer or editor.

Update existing test fixtures for the new `PickerPreview.top_line` field. Update the existing test that asserted wheel over the preview does nothing so it asserts the result list stays unchanged while the preview now scrolls. Do not delete tests.

## Implementation order

1. Add `PreviewView`, integrate it into `PreviewState` and `preview_menu`, pass explicit `top_line` through `PickerPreview`, update the renderer, and sync preview body height. Default behavior remains focus-centered. Add state and renderer tests.
2. Extend the active layout and mouse action routing for the preview rect, add `PreviewState::scroll_view` within the loaded slice, and wire main and symbol preview handlers. Add mouse and app tests.
3. Add the worker anchor and window refill logic with edge prefetch, preserving the current slice until the new one arrives. Add refill and stale-result tests.

Each step should build and pass its tests before moving on. Suggested commits:

- `feat(preview): add preview viewport state`
- `feat(app): scroll picker preview with wheel`
- `feat(preview): refill preview windows near scroll edges`

## Validation

Run before finishing:

```sh
cargo fmt --check
cargo clippy -q --workspace --all-targets -- -D warnings
cargo test -q --workspace
```

Manual check in the TUI: open Files or Live Grep with a long file preview, wheel over the preview and confirm only the preview moves, wheel over the results and confirm the preview follows the new selection, select another row and confirm the preview resets to that row's focus line, scroll to the first and last lines, scroll past the initial loaded window in a file with more than 2,000 lines, resize between side-by-side and stacked layouts, and confirm loading or absent previews consume the wheel without changing selection.
