# Picker horizontal scrolling

Status: proposed.

## Problem

The picker result lists and the picker preview truncate their content at the right edge. There is no horizontal viewport state, so long paths, details, and source lines cannot be read without widening the terminal. Horizontal wheel events over the picker are currently consumed and ignored.

Vertical scrolling already has separate view state for results and preview, with mouse routing based on the pointer position. Horizontal scrolling needs the same separation: the result list and the preview keep independent left columns, and the wheel over one pane does not move the other.

## Interaction reference

Local and upstream sources used:

- Neovim `v0.12.6` docs: `'mousescroll'` defaults to `ver:3,hor:6`; `zl` and `zh` move the view horizontally by a count of characters, and horizontal wheel scrolling applies to the window under the pointer when wrapping is off.
- `telescope.nvim` `5063384`: `lua/telescope/previewers/buffer_previewer.lua` defines `scroll_horizontal_fn` with `zl` and `zh` and a count; the preview scrolls as its own window rather than moving the result list.
- `snacks.nvim` `ad9ede6`: picker list and preview keep separate windows and views; the pointer position selects which view receives the scroll.
- Kawi already uses `WHEEL_LINES = 3`, `WHEEL_COLUMNS = 6`, and `horizontal_wheel_delta` for editor horizontal scrolling. Shift or Control with a horizontal wheel pages by the viewport width in the editor.

Kawi does not have Neovim windows or editor cursor rules inside the picker. The behavior to match is the ownership split and the wheel steps: the pointer selects the pane, the pane owns its left column, and one horizontal wheel notch moves six columns.

## Scope

In scope:

- Horizontal mouse wheel scrolling over the main picker result list and the symbol picker result list.
- Horizontal mouse wheel scrolling over the preview body for both pickers.
- Independent horizontal view state for results and preview, with clamping to the available content and preservation across vertical scrolling and selection changes.
- Horizontal clipping in the result row renderer and preview renderer, including wide characters, tabs, syntax spans, special-key placeholders, and the preview focus highlight.
- Width synchronization from the actual layout on open, resize, frame render, and mouse hit test.

Out of scope:

- Keyboard bindings for horizontal scrolling. Picker keys remain query editing and selection; adding new picker defaults is a separate decision.
- Horizontal scrolling of the prompt, title, footer, divider, plugin settings pickers, Git status picker, replace menu, or other editor panels. The prompt already follows its cursor.
- Preview clicks, preview focus, and click-to-open. The preview remains read-only and non-focusable.
- Horizontal refill of the preview worker. Refill stays vertical; horizontal bounds use the currently loaded slice.
- Horizontal scrollbars, smooth scrolling, configurable wheel speed, and per-row horizontal offsets.
- Changing vertical wheel behavior or `WHEEL_LINES`.

Do not add dependencies, do not reuse `kawi_editor::Viewport` for picker state, and do not put view state only in `PickerMenu` or `PickerPreview`. Frame snapshots are read-only and cannot own input invariants.

## Shared mouse behavior

Horizontal wheel input uses `crate::mouse::horizontal_wheel_delta`:

- `ScrollRight` increases the left column, moving content left.
- `ScrollLeft` decreases the left column, moving content right.
- One notch moves `WHEEL_COLUMNS` (6) columns.
- Shift or Control with a horizontal wheel pages by the text viewport width, matching the editor. The page width excludes the preview gutter for the preview and equals the results rect width for the result list.

`picker_mouse_action` hit-tests the results rect before the optional preview rect, as it does for vertical wheel input:

- Horizontal wheel over results targets the result list.
- Horizontal wheel over preview targets the preview.
- Clicks, drags, vertical wheel, and events over prompt, footer, divider, or outside the frame keep their existing behavior. Preview clicks remain no-ops.

Main picker and symbol picker handlers both call the shared action routing. Result-list horizontal scrolling changes only the list left column; it does not change selection, schedule a preview refresh, or submit a search. Preview horizontal scrolling changes only the preview left column; it does not change selection, result top, preview target, or refill state.

## Picker result view state

Extend `PickerView` in `crates/kawi-picker/src/state/view.rs` with:

- `left: usize`: zero-based first visible display column of the row text.
- `width: usize`: visible row width used for page steps and clamping.
- `max_left: usize`: largest useful left column for the current rows and width.

Invariants:

- If `width == 0` or `height == 0`, `left == 0` and `max_left == 0`.
- Otherwise `left <= max_left`.
- `left` is independent of `top`, `selected`, and the number of visible rows.

The leading result icon stays fixed at the left edge of the row. `left` applies to the text content after the icon: sanitized primary text followed by optional detail text. The icon is an affordance, not scrollable content, so it never gets cut by a wide glyph or scrolls out of view. Rows without an icon use the full row width for text.

`max_left` is the largest per-row overflow:

```text
max_left = max over rows(
    content_width - text_viewport_width
)
```

where `content_width` is the display width of the sanitized primary plus optional detail, and `text_viewport_width` is the row width minus the fixed icon width when that row has an icon. Rows whose text fits contribute zero. This accounts for rows with and without icons without reserving a blank icon column for iconless rows.

The `kawi` app computes the bound because icon presence depends on the picker kind, row path, and the icons setting. The calculation lives beside the existing picker row icon mapping so the renderer and the bound use the same icon decision.

`Picker` exposes `view_left`, `set_view_width(width, max_left)`, and `scroll_view_horizontal(delta, page)`. `set_view_width` updates the bounds and clamps `left`. `scroll_view_horizontal` applies the wheel step or page step and clamps to `max_left`.

Reset rules:

- A new query or cleared hits resets `left` to zero together with the vertical top.
- A different result set replaces rows and clamps on the next width sync; it does not force a reset while workspace symbol results stream in.
- Changing the selected row, moving vertically, clicking a row, or opening a result keeps `left`.
- A zero-width or zero-height view resets `left`. Restoring the view starts from column zero.
- Resizing the results rect clamps `left` to the new bound.

`PickerMenu` gains `left: Option<usize>`. Main and symbol pickers pass `Some(picker.view_left())`; fallback menus without horizontal state pass `None`, which the renderer treats as zero.

## Preview view state

Extend `PreviewView` in `crates/kawi/src/app/preview/view.rs` with:

- `left: usize`: zero-based first visible display column of source text.
- `width: usize`: visible text width, excluding the line-number gutter.
- `max_left: usize`: largest useful left column for the loaded lines and width.

Invariants:

- If `height == 0`, `width == 0`, or there are no loaded lines, `left == 0` and `max_left == 0`.
- Otherwise `left <= max_left`.
- `left` is independent of `top`, `focus_line`, and the selected result.

`PreviewState` exposes `left`, `set_view_width(width, tabstop)`, and `scroll_horizontal(delta, page)`. `set_view_width` measures the widest loaded line with `display::screen_len(line, tabstop)`, sets `max_left = widest_line.saturating_sub(width)`, and clamps `left`. The gutter width comes from the shared line-number gutter helper used by the renderer, so the width sync and renderer agree.

The bound covers the currently loaded preview slice, because the worker does not load every line. Refill stays vertical. When a refill replaces the slice, `left` is preserved and then clamped to the new widest loaded line. Scrolling horizontally never schedules a refill.

Reset rules:

- A new preview target resets `left` to zero together with `top`.
- Clearing, hiding, or collapsing the preview to zero width or height resets `left`.
- Vertical scrolling, focus changes within the same target, and preview refills preserve `left` when it remains within the new bound.
- Resizing the preview text width clamps `left`.

`preview_menu` passes `left: preview.left()` to `PickerPreview`. Main and symbol previews share `PreviewState`, so both receive the same behavior.

## Rendering

### Result rows

`draw_results` reads `picker.left.unwrap_or(0)` and passes it to `draw_result`.

`draw_result` keeps the leading icon fixed and clips the text area after it:

- Primary and detail are sanitized as before.
- The primary is rendered from the horizontal offset for up to the text viewport width. When the offset is past the primary width, the visible detail starts at the corresponding offset inside the detail.
- Primary keeps the row foreground and strikethrough state; detail keeps the line-number color and is not struck through.
- At left column zero, existing truncation behavior is preserved.
- At nonzero offsets, display-column slicing uses the existing screen slicing helper so grapheme clusters are never split and a wide glyph cut by the left edge becomes blank padding. Tabs use the same display-width convention as the existing row renderer.
- Empty remaining space is padded with the normal row background. Rows shorter than the offset show only their fixed icon, if any, and padding.

The row renderer does not clamp state. It renders the snapshot it receives; state sync keeps `left` within bounds.

### Preview body

`draw_preview` reads `preview.left` into its local view and uses it consistently for all body layers:

- Source text lines are sliced from `left` to `left + text_width` with the preview tabstop.
- `SpanView.leftcol` uses the same left column so syntax spans are clipped and offset identically.
- `SpecialKeyArea.leftcol` uses the same left column so nonprintable placeholders stay aligned.
- The focus highlight patches the visible slice of the focus line, not the unscrolled line.
- Line numbers and gutter width remain fixed and unaffected by horizontal scrolling.
- The title is unaffected.

The renderer remains a pure read of `PickerPreview` and does not clamp or mutate state.

## Geometry and synchronization

Extend the existing active-picker layout sync helper to synchronize view widths as well as heights:

- Results width from `layout.results.width`.
- Preview text width from `layout.preview.width` minus the preview line-number gutter for the preview's `total_lines`.
- Editor tabstop for preview line measurement.

Sync points remain before building the frame and before hit testing picker mouse input. If the preview is hidden by the layout, its text width is zero and the view resets. If the preview state is created after a sync, it starts empty and the next sync sets its bounds.

Computing the picker `max_left` scans the loaded rows on sync. The picker caps rows at `MAX_ROWS = 2_000`; this bounded scan is small compared with frame rendering and avoids storing stale width caches across query, icon, and resize changes.

## Tests

Add focused tests near the code, with sentence names and one claim each.

`kawi-picker` state tests:

- Horizontal scrolling moves the view by the wheel delta and clamps at zero and `max_left`.
- A page step moves by the visible width and clamps to `max_left`.
- Content narrower than the view keeps `left` at zero.
- Resizing the view clamps an existing left offset.
- A zero-width or zero-height view resets `left`.
- A new query resets `left`; selection and vertical scrolling preserve it.

`kawi-tui` renderer tests:

- A nonzero result left offset hides the fixed icon's text prefix and shows later primary text.
- Detail text enters the row after the primary is scrolled past.
- Wide characters cut by the left edge render blank padding instead of splitting.
- The left offset does not change icon position or selection colors.
- Preview source lines start at the explicit left column.
- Syntax spans, special-key colors, and focus highlighting follow the explicit left column.
- Line numbers stay fixed when the preview scrolls horizontally.

`kawi` state and integration tests:

- Preview horizontal scrolling moves `left` and clamps to the widest loaded line minus the text width.
- Page horizontal scrolling moves by the preview text width.
- A new preview target and a cleared preview reset `left`; a vertical scroll and a refill preserve it.
- Resizing the preview width clamps `left`.
- `preview_menu` exposes `left`.
- Horizontal wheel over main picker results scrolls only results and leaves selection and preview unchanged.
- Horizontal wheel over main picker preview scrolls only preview and leaves results and selection unchanged.
- Symbol picker horizontal wheel over results and preview follows the same routing.
- Horizontal wheel over prompt, footer, or outside the frame remains a no-op.
- Shift or Control with horizontal wheel pages the target view.
- Picker mouse events still never reach the explorer or editor.

Update existing tests that asserted horizontal wheel was a no-op so they assert the new target-specific behavior. Update fixtures for the new `PickerMenu.left` and `PickerPreview.left` fields. Do not delete tests.

## Implementation order

1. Add picker result horizontal state, content-width bound synchronization, result renderer clipping, `PickerMenu.left`, and horizontal result wheel routing for both pickers. Add state, renderer, and mouse tests. Preview horizontal wheel remains a no-op in this step.
2. Add preview horizontal state, width and tabstop synchronization, preview renderer clipping, `PickerPreview.left`, and horizontal preview wheel routing for both pickers. Add state, renderer, and mouse tests.

Each step should build and pass its tests before moving on. Suggested commits:

- `docs: design picker horizontal scrolling`
- `feat(picker): scroll picker results horizontally`
- `feat(preview): scroll picker preview horizontally`

## Validation

Run before finishing:

```sh
cargo fmt --all -- --check
cargo clippy -q --workspace --all-targets -- -D warnings
cargo test -q --workspace
```

Manual check in the TUI: open Files or Live Grep with long result paths and long preview lines, wheel horizontally over results and confirm only results move, wheel horizontally over preview and confirm only preview moves, scroll vertically and change selection and confirm horizontal offsets stay, resize between wide and stacked layouts and confirm offsets clamp, and confirm short content and prompt/footer/outside wheel input do not move either view.
