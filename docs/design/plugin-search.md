# Fuzzy finder search and replace plan

Status: Proposed, 2027-01-02, for R6 in
`docs/design/rust-sdk-roadmap.md`. This expands the implemented file-search
baseline in `docs/design/plugin-fuzzy-finder.md`. Live grep, preview,
replacement, and the UI primitives they need are not implemented.

## Context

`fuzzy-finder` currently searches workspace file names and opens the selected
path. It deliberately has no content search, preview, multi-select, or
replacement.

R6 keeps one search plugin instead of adding a second picker. File search and
live grep share query editing, streaming jobs, cancellation, display
sanitization, selection, scrolling, and cleanup. Two plugins with those same
rules would drift and duplicate fixes. File search remains the baseline; its
behavior and performance limits do not change unless an accepted primitive
needs an explicitly tested migration.

More Neovim-style ports follow this work. Each port uses the public contract
first. When a named workflow cannot be built or stays over budget, record the
finding in the roadmap, add the smallest general primitive through a contract
revision, and reuse it in later plugins. Do not add a host function named
after one plugin.

## Behavior

### Live grep

The plugin adds a live grep command alongside `find-files`. An empty query does
not start a search. A query change cancels the previous search and starts a
new one, and a late result from an old query can never be displayed or acted
on.

Search runs `rg` as a process job in the workspace without a shell. Pattern
text is passed as one argument. Output uses a format with unambiguous path and
match boundaries. Plain `path:line:column:text` parsing is not sufficient
because a path may contain colons, newlines, control characters, or invalid
UTF-8 bytes.

Result rows carry the raw workspace path, line, column, and match text.
Display text is escaped and clipped independently, so a filename or matched
line cannot inject terminal controls or hide its real value. The plugin bounds
candidate count, path size, line length, total stored bytes, and displayed
rows using the existing process-output and overlay budgets.

Selecting a result opens its buffer and places the cursor on the match. A
missing match or changed file is reported without changing unrelated editor
state. If preview exists, selection also drives the preview pane.

### Replace

Replacement operates on the current match or an explicit multi-selection.
Replace-all is a separate action with a confirmation that states the number of
files and matches. The plugin never derives edits from stale search output.

For each target, the current buffer or file content is read again, the match is
located against the active revision, and the replacement is applied as an
exact-revision edit. A revision conflict rejects that target instead of
overwriting newer text. Edits in one file are applied in one checked batch
where the host permits it so undo does not split one replace action into many
entries. If an apply fails after earlier files changed, the plugin reports the
partial result and which files changed.

Replacement opens or updates buffers and does not save files implicitly.
Cancellation stops pending targets. Completed edits remain undoable through
the normal editor undo history.

### Preview later

Preview is a separate slice after grep and replace work with the existing
contract. The selected match provides a read-only view of its file around the
matching line. Preview reads obey the same workspace and buffer scopes as
opening a file; a surface or pane handle grants no read access.

Preview updates when selection changes and cancels old reads. It escapes
control characters, and the host measures wide glyphs and clips long lines. It
does not take keyboard focus by default. Mouse clicks may focus or scroll it
only after the input and viewport primitives exist.

### Pointer and scrolling

Keyboard access remains complete for every search, preview, scroll, and replace
action. Mouse is an optional accelerator, not the only path.

Clicking a result selects it. Wheel input scrolls the pane under the pointer
when one exists. A drag captures until release, cancel, focus loss, or surface
close. Unhandled wheel input follows the host's normal routing instead of
being consumed by the plugin. Horizontal scrolling uses the same viewport
state as keyboard scrolling and clamps at content bounds.

## Architecture

The plugin stays one crate with separate file and grep modes over shared
components. The split follows established picker designs such as
Telescope.nvim, where finder, entry mapping, sorting, preview, layout, and
actions are independent pieces ([Telescope developer
guide][telescope-developers]).

- Mode code owns its source command, output parser, match identity, and
  actions.
- Shared code owns the query, session loop, held futures, selection, display
  rows, result limits, and cleanup.
- Preview code owns the read-only content source binding and viewport state,
  not terminal layout or input capture.
- Replacement code owns target collection, current-content lookup, exact
  revision edits, partial failure reporting, and stale-target cancellation.

Extract existing fuzzy-finder modules into shared modules only when the grep
mode uses them. Do not create a generic trait layer or future mode registry
before there is a second consumer.

## UI primitives

The existing overlay handles query text, plain rows, list selection, and a
vertical row offset. It cannot express a preview pane, horizontal scrolling,
styled match spans, resize updates, or pointer events.

The candidate primitives in `docs/design/rust-sdk-roadmap.md` are the starting
investigation queue, not approved API. Each slice first tries the existing
contract and records the exact blocked workflow. Existing findings R3.7 and
R3.8 are evidence for overlay geometry and styled content, but do not queue an
API by themselves.

| Workflow | Existing composition | General primitive needed when blocked |
| --- | --- | --- |
| Preview beside results | Overlay rows only, or opening the file | Surface, panes, and focus; content source; styled text and spans; viewport |
| Horizontal and vertical scrolling | One overlay row offset | Viewport and navigation state with cell-to-content mapping |
| Mouse selection, wheel, drag | Key and paste events only | Per-surface input events with pointer, wheel, drag, resize, and close |
| Match highlights, wide glyphs, icons | Plain lines | Styled spans, glyph width measurement, and fallback text |
| Resize and pane focus | Committed height at open only | Surface geometry, focus events, and cleanup rules |

Keep ownership at the existing boundary. The host owns terminal cells, theme
resolution, width, clipping, hit testing, real input, and limits. The plugin
owns content, pane rectangles, viewport origin, selection, cursor state, and
actions. Existing path, buffer, and capability scopes still control content
access.

Each accepted primitive is its own contract revision and PR. It includes WIT,
metadata, SDK bindings, fixtures, conformance, denial tests, limit and edge
tests, documentation, and rebuilds of every example plugin and the markers
baseline. Do not add `ui.preview`, `ui.mouse`, or `ui.horizontal-scroll`
shortcuts. Existing overlay, panel, and picker interfaces stay unchanged until
a revision intentionally replaces or wraps shared behavior without aliases.

## Implementation order

1. Add live grep on the existing contract. Reuse the fuzzy-finder session and
   streaming patterns, test cancellation and stale results, and record every
   gap in the roadmap.
2. Add replacement using the current read and edit APIs. Cover multi-buffer
   revisions, partial failure, undo, and cancellation before touching UI
   primitives.
3. Add preview by first recording the blocked composition, then adding the
   smallest general primitives it needs, one per revision. Integrate preview
   and measure the added cost.
4. Add two-axis viewport and input events when a named horizontal-scroll or
   pointer workflow blocks. Add pointer support without regressing keyboard
   interaction or terminal resizing.
5. Use later Neovim-style ports to exercise the new primitives. When a port
   blocks, repeat the finding and primitive loop instead of extending an API
   speculatively.
6. Rebuild all example plugins and rerun existing behavior and performance
   gates after every contract revision.

## Verification

### Live grep tests

Cover empty and overlong queries, query replacement during a running job, and
results arriving after cancellation or close. Parse paths containing colons,
newlines, control bytes, spaces, and invalid UTF-8. Test stream chunks split
through paths, line numbers, and UTF-8 scalars. Reach every result, line, and
byte limit. Cover missing `rg`, failed spawn, denied command, unsuccessful
exit, truncation, and terminal-before-drain ordering.

### Replacement and preview tests

Replace a single match, multiple selected matches, and all matches in one file
and across buffers. A buffer edit between search and replace must reject the
stale target. Cover duplicate or overlapping results, line-ending changes,
read-only and denied paths, a failed edit after an earlier file changed,
cancellation during apply, and undo grouping. Preview tests cover missing
files, non-UTF-8 content, huge and long lines, scroll bounds, content changes,
scope denial, and stale reads.

### Pointer and viewport tests

Cover clicks inside and outside each pane, clipped and hidden panes, wheel
routing, drag capture and release, focus loss during drag, resize, narrow
terminals, event queue limits, and event floods. Every pointer action has a
keyboard test with the same result.

### Performance

Keep the existing 100,000-file file-search gates green. Measure live grep
first result, streaming throughput, memory at the result cap, and stale
cancellation. Measure replacement across large result sets, preview update and
scroll latency, and pointer event handling under a sustained stream.

Record each baseline before changing a host primitive. Run release timing
gates on the named forcing-wave machine with the same worst-of-three rule.
Use deterministic host-call and allocation counters in ordinary CI where they
catch a regression. Measure each new primitive's boundary cost at
representative, ten-times, and near-limit sizes instead of inferring it from
plugin timings. Do not relax existing limits to fit new features.

## Contract records

Every blocked workflow goes into the roadmap findings log with the plugin,
action, failed composition, severity, and smallest general primitive. Accepted
primitives link their resolving PR. Rejected requests keep the existing
alternative. Deferred requests stay evidence and are not scheduled until a
named workflow or another port needs them.

[telescope-developers]: https://github.com/nvim-telescope/telescope.nvim/blob/master/developers.md
