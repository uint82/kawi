# Picker floating window model

Status: proposed.

## Problem

Picker modals share `Picker`, but they do not have a window view. `Picker` stores `selected` and no top row. `draw_results` derives the first visible row from `selected` and `results.height` through `picker_start`, so the list can only scroll by moving the selection. There is no state for "the view is at row N while the cursor is still visible lower down".

Mouse input cannot reach pickers anyway. `App::handle_mouse` returns a no-op for `self.picker`, and `self.symbol_picker` is missing from that guard. Clicks and the wheel therefore do nothing in picker modals, and each picker relies on implicit rendering behavior instead of a common window model.

## Neovim reference

Local sources used:

- Neovim `v0.12.6`, `/usr/share/nvim/runtime/doc/api.txt`, sections `floating-windows` and `api-floatwin`. Floats are real windows created with `nvim_open_win` (`relative = "editor"`, size and position in config) that display a buffer and have their own cursor and view.
- `telescope.nvim` `5063384`:
  - `lua/telescope/pickers.lua`: prompt, results, and preview are separate floats created through `popup.create`; `set_selection` sets the results window cursor; `update_scroll` preserves topline and cursor across layout changes; `full_layout_update` reacts to resizing.
  - `lua/telescope/mappings.lua`: default insert mappings bind `<LeftMouse>` to `actions.mouse_click` and `<2-LeftMouse>` to `actions.double_mouse_click`.
  - `lua/telescope/actions/init.lua`: `mouse_click` reads `vim.fn.getmousepos()`, acts only when `pos.winid == picker.results_win`, and calls `set_selection(pos.line - 1)`. `double_mouse_click` selects and then calls `select_default`. Preview has its own scroll actions in `actions/set.lua` and `lua/telescope/pickers/scroller.lua`.
- `snacks.nvim` `ad9ede6`:
  - `lua/snacks/picker/core/list.lua`: the list owns `top`, `cursor`, and `state.height`; `_scroll` moves `top` and clamps the cursor inside the visible rows; `_move` changes the cursor and reveals it; rendering draws from `top`; `WinResized` updates height; `WinScrolled` resets native topline because the model owns it.
  - Same file: wheel keys are intercepted with `vim.on_key`, the target list is selected with `vim.fn.getmousepos().winid`, and the list is scrolled by `mousescroll`.
  - Same file: `CursorMoved` converts the window row (`cursor row - topline + 1`) to a model index and moves the selection, so clicking a row selects it.
  - `lua/snacks/picker/config/layouts.lua` and `lua/snacks/win.lua`: layout is declarative geometry, window creation is separate, and windows use `relative = "editor"`.

The useful parts for Kawi are the state split and input rules, not Neovim's window tree. A list needs geometry (`Rect`), a view (`top`, `height`), a cursor (`selected`), content (`rows`), and input routed to the window under the pointer. Wheel scrolls the viewport and keeps the cursor visible. A click selects the row under the pointer. A double click opens it.

## Mapping to Kawi

| Neovim concept | Kawi equivalent | Owner |
| --- | --- | --- |
| Float geometry and layout | `PickerLayout` (`frame`, `prompt`, `results`, `preview`) | `kawi-tui::picker_layout` |
| Window height after resize | `layout.results.height` | `kawi-tui`, synced by `kawi` |
| Buffer content | `Picker.rows()` and query state | `kawi-picker` |
| Window view (`topline`, height) | `PickerView { top, height }` | `kawi-picker` |
| Window cursor | `Picker.selected` | `kawi-picker` |
| `getmousepos().winid` hit test | `Rect::contains` on the active picker's `results` rect | `kawi` input layer |
| Wheel scrolling the list | `wheel_delta` then `Picker::scroll_view` | `kawi` input layer, `kawi-picker` state |
| Click selects, double click opens | picker mouse handler plus existing open paths | `kawi` input layer, existing outcomes |
| Rendered window snapshot | `PickerMenu` with explicit `top` | `kawi` frame, `kawi-tui` renderer |

## Scope

In scope:

- The shared `Picker` list view state, keyboard selection reveal, row replacement clamping, and wheel scrolling.
- Rendering the main picker and the LSP symbol picker from explicit view top.
- Mouse routing for `App.picker` (all `PickerKind` variants) and `App.symbol_picker`: left click selects, double click opens, vertical wheel scrolls over the results rect.
- Keeping view height synchronized with the actual layout results height on open, resize, and render.

Out of scope:

- Plugin prompt and plugin settings pickers. They use `Picker` and `PickerMenu`; they will keep the old fallback rendering by passing `top: None`, and their early-return mouse handling stays unchanged.
- Git status view, replace menu, completion, diagnostic popup, pager, explorer, terminal, and debug panels.
- Preview pane scrolling. Preview keeps following the selected row as it does now.
- Horizontal wheel, prompt cursor placement by mouse, scrollbars, and a generic floating window manager or z-order tree.
- Paging sizes. `PAGE_ROWS` stays 10 and keyboard navigation keeps wrapping.

Do not add dependencies, do not reuse `kawi_editor::Viewport` (it carries editor-specific `leftcol` and scrolling rules), and do not put view state only in `PickerMenu` (the renderer is a read-only snapshot and cannot own input invariants).

## State model

Add a small `PickerView` value under `crates/kawi-picker/src/state/`, owned by `Picker` as a private field with default `top = 0`, `height = 0`. Keep selection in `Picker.selected`.

Invariants after every mutation:

- Empty rows mean `top == 0` and `selected == None`.
- With a nonempty list and `height > 0`, `top <= rows.len().saturating_sub(height)` and `selected` is inside `[top, min(top + height, rows.len()))`.
- With `height == 0`, `top == 0` and selection may still move; the next nonzero height reveals it.
- `top` is always clamped with saturating arithmetic. Wheel deltas are `isize`, row counts are capped by `MAX_ROWS`.

Picker API additions:

- `view_top() -> usize` for `PickerMenu`.
- `set_view_height(height: usize)` clamps `top` and reveals `selected`.
- `scroll_view(delta: isize)` clamps `top` to the scroll range, then clamps `selected` into the visible range. The viewport moves first; selection only follows when it would leave the window.
- `click_row(offset: usize) -> bool` selects `top + offset` when it is in bounds, keeps `top`, and reports whether selection changed.

Behavior of existing operations:

- `navigate`, `set_selected` (Home, End), and `select_symbol` keep their current wrap or clamp behavior, then reveal the new selection by moving `top` the minimum amount needed.
- `refresh` still resets selection to row 0 and now resets `top` to 0.
- `clear_hits` resets rows, selection, and `top`.
- `replace_rows` keeps the current key-preserving selection logic, clamps `top` to the new maximum, and reveals the resulting selection. This keeps appended git log rows and rebuilt symbol rows from jumping.
- `needs_more_rows` is unchanged. Wheel scrolling moves the selection near the bottom as it clamps into view, so lazy git log loading still triggers.

## Geometry and height synchronization

Renderer and input must use the same layout. Today `picker_area` is private to `crates/kawi-tui/src/render/picker/mod.rs`. Move the area calculation into `crates/kawi-tui/src/picker_layout.rs` and call it from both the renderer and the app. Keep the current screen area formula unchanged.

Add one helper for the active picker's layout data (active modal, preview enabled flag, results rect) and use it from both `app/frame.rs` and the mouse path. Preview flags must not be decided separately:

- Main picker: `preview::has_file_preview(kind)`.
- Symbol picker: `true`.
- Preserve the existing frame precedence when choosing the active picker.

Sync the active picker's `PickerView.height` from `layout.results.height` at two points:

1. Before building the `Frame` in `draw_frame`, so the next rendered slice matches the viewport.
2. Before hit testing in the picker mouse path, so a resize and mouse event in the same input batch use the new height.

Do not sync height in the renderer. `Frame` is immutable and rendering should stay a pure read of the model.

## Rendering

Add `top: Option<usize>` to `PickerMenu` in `crates/kawi-tui/src/frame.rs`.

- Main picker and symbol picker menus pass `Some(state.view_top())`.
- Plugin settings, plugin prompt, and git status menus pass `None`. `draw_results` uses `picker.top.unwrap_or_else(|| picker_start(rect.height, picker.selected))`, preserving their existing derived scrolling.
- `picker_start` stays for the fallback and for the replace menu. Do not clamp in `draw_results`; `PickerView` owns the invariant.
- Preview rendering, footer, title, and layout are unchanged.

## Mouse routing

Add `crates/kawi/src/app/picker/mouse.rs` so `app/picker.rs` does not grow further. Route picker mouse input in the existing modal dispatch in `App::handle_mouse`, before the blanket no-op that currently catches `self.picker`. Handle `self.picker` and `self.symbol_picker` together, and consume all mouse events while either modal is open so they cannot leak to the explorer or editor. Preserve the existing earlier handlers and modal dismissal side effects.

Hit test only `layout.results`:

- Left button down inside results:
  - `offset = mouse.row - results.y`.
  - Ignore the click when `view_top + offset >= rows.len()`.
  - Select with `click_row(offset)`. A single click only selects and updates preview.
  - Register a double-click against row identity, not row index. A second click on the same row within 400 ms opens it. A click on another row starts a new click target.
- `ScrollUp` and `ScrollDown` inside results: convert with `crate::mouse::wheel_delta` (3 rows) and call `scroll_view`. Do not scroll when the pointer is over the prompt, preview, footer, or outside the frame.
- Prompt clicks, preview clicks, other buttons, horizontal wheel, and drags are no-ops while the modal consumes them. Preview mouse scrolling is not added.

Extract the double-click timer from `crates/kawi/src/app/explorer/model.rs` into `crates/kawi/src/mouse.rs` as a small generic tracker keyed by a target value. Take the timestamp as a parameter so tests do not sleep. Switch the explorer to the helper and keep its 400 ms threshold, same-target check, and reset-after-double-click behavior. Store the picker tracker with the picker session so closing or replacing a session clears it.

## Reusing open paths

Mouse activation must not duplicate open logic.

- Main picker: extract the `PickerOutcome::Open(row)` arm of `handle_picker_key` into a helper shared by Enter and double click. It must preserve the special cases for `GitBranches`, `GitLog`, and `GitCommitFiles`, session restoration, and error reporting from `open_picker_row`. Put the helper in a new module under `app/picker/` rather than growing `picker.rs`.
- Symbol picker: add a session click helper that selects a visible row and schedules preview exactly like the key path does. Extract symbol `Open` outcome handling from `handle_symbol_picker_key` so double click runs the same `open_row` flow, including asynchronous resolve and jump-after-resolve behavior.
- Mouse clicks and wheel do not change the query, so the main session's `QueryChanged` search submission remains key-only.

## Tests

Add focused tests near the code, with sentence names and one claim each.

`kawi-picker` view and selection tests:

- Scrolling down moves the top and keeps the selection inside the view.
- Scrolling clamps at the first and last page.
- Scrolling respects the current selection when it is still visible.
- Setting the height clamps the top and reveals the selection.
- Arrow and page navigation still wrap and reveal the selection.
- Home and End reveal the first and last rows.
- Filtering rows resets the top to zero.
- Replacing rows keeps the top when enough rows remain.
- Shrinking rows clamps the top and selection.
- Clicking a visible row selects its absolute index.
- Clicking past the last row leaves the selection unchanged.
- Scrolling an empty list leaves the top at zero.

`kawi-tui` rendering tests:

- An explicit top draws that row first.
- A missing top keeps the existing selection-derived start.
- Picker area helper and layout tests keep the current geometry.

`kawi` app tests:

- A single click selects a picker row without opening it.
- A click maps the visible offset through the current top.
- A double click on the same row opens through the shared open path.
- A double click on a different row only selects that row.
- A click outside results does not change selection or reach the editor.
- Wheel over results scrolls the list and selection as expected.
- Wheel over the preview or prompt does not scroll the results.
- Symbol picker click selects and refreshes preview scheduling.
- Symbol picker double click uses the existing open resolve path.
- Resizing updates the view height and keeps selection visible before the next frame.
- Picker mouse events never reach the explorer or editor.
- Plugin settings and git status rendering still use the fallback path.
- Double-click tracker tests cover same target, different target, timeout with an explicit timestamp, and reset after a double click.

Update existing test fixtures only for the new `PickerMenu.top` field. Do not delete tests.

## Implementation order

1. Add `PickerView` and selection clamp/reveal integration in `kawi-picker`, with unit tests.
2. Share picker area geometry in `kawi-tui::picker_layout`, add `PickerMenu.top`, update renderer, frame menu construction, and app height sync. Main and symbol pickers pass explicit top; plugin and git status pass `None`.
3. Extract and reuse the double-click tracker in `kawi/src/mouse.rs`, updating explorer and its tests without changing behavior.
4. Add `app/picker/mouse.rs`, wire main and symbol picker mouse routing, extract shared open outcome helpers, and add app tests.

Each step should build and pass its tests before moving on. Suggested commits:

- `feat(picker): add explicit list view state`
- `feat(picker): render rows from explicit view top`
- `refactor(input): share double click tracking`
- `feat(app): handle mouse in picker modals`

## Validation

Run before finishing:

```sh
cargo fmt --check
cargo clippy -q --workspace --all-targets -- -D warnings
cargo test -q --workspace
```

Manual check in the TUI: open Files or Live Grep with enough rows to overflow, use the wheel over the list, click a row, double click a row, resize until preview stacks, and confirm the selection stays visible and the preview still follows selection.
