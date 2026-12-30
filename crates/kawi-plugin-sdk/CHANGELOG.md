## 0.16.0 - 2026-12-30

### Breaking

- Bump the SDK and WIT package to 0.16.0 (`kawi:plugin@0.16.0`).
- Components built against `kawi:plugin@0.15.0` must be rebuilt with this release.
- Add `resolved-path` to the `buffer-info`, `buffer-state`, and `state` records. Update plugin code that constructs or destructures these records.
- The `callback` variant gains a `process-job(process-job)` case. Update exhaustive matches in `on-callback`.

### Added

- Add `resolved-path` to buffer and editor state records with the resolved absolute path, or no value when the path cannot be resolved.
- Add `process-jobs.open-background` to start a job without event streams and `process-jobs.drain` to collect queued output and terminal status.
- Add the `job-drain` and `process-job` records and the `process-job` callback variant for background job completion.

## 0.15.0 - 2026-12-25

### Breaking

- Bump the SDK and WIT package to 0.15.0 (`kawi:plugin@0.15.0`).
- Components built against `kawi:plugin@0.14.0` must be rebuilt with this release.

### Added

- Add `editor_read::get_lines` and `editor_buffers::get_lines` for bounded line reads without copying the full buffer.
- Add the `line-range` record with the buffer ID, revision, start line, and snapshot lines.
- Range reads omit line terminators, cap requests at 10000 lines, return an empty range at or past EOF, and reject larger requests with `INVALID_PARAMS`.

## 0.14.1 - 2026-12-22

### Added

- Add `WIT_VERSION`, which reports the bundled `kawi:plugin@0.14.0` contract version.

### Changed

- Bump only the SDK crate to 0.14.1. Components built for `kawi:plugin@0.14.0` load without a rebuild.

## 0.14.0 - 2026-12-20

### Breaking

- Bump the SDK and WIT package to 0.14.0 (`kawi:plugin@0.14.0`).
- Components built against `kawi:plugin@0.13.0` must be rebuilt with this release.
- Make `lifecycle.init`, `invoke-command`, `on-event`, and `callback-handler.on-callback` async.
- Make `ui_prompt::input`, `select`, `confirm`, `ui_overlay::wait`, and `ui_picker::pick` async.
- Replace `process_jobs::open` and `task_runner::start` polling with async calls that return streams and terminal futures. Remove `poll` and exited event variants.
- Kawi no longer runs plugins as OS processes.

### Added

- Add `editor_buffers_write::create` and `close` for plugin-owned scratch buffers.
- Add `$PLUGIN_DATA` managed storage for persistent plugin files.
- Allow panels, progress items, prompts, pickers, and overlays from different plugins to coexist within host UI limits.
- Add a foreground focus queue for prompts, pickers, and overlays with `UI_LIMIT` when full.
- Re-export `FutureReader`, `StreamReader`, and `OVERLAY_NOT_FOUND`.
- Add `PROGRESS_NOT_FOUND`, `UI_LIMIT`, `JOB_NOT_FOUND`, `JOB_LIMIT`, `JOB_CLOSED`, `JOB_QUEUE_FULL`, `BUFFER_MODIFIED`, and `BUFFER_NOT_OWNED` error codes with matching `ErrorKind` variants.

### Changed

- Build the plugin runtime by default. `--no-default-features` omits it.

## 0.13.0 - 2026-11-16

### Breaking

- Bump the SDK and WIT package to 0.13.0 (`kawi:plugin@0.13.0`).
- Components built against `kawi:plugin@0.12.0` must be rebuilt with this release.
- Process plugins remain on protocol minor 12. The new interface and host methods are available only to WebAssembly components.

### Added

- Add the `task-runner` interface for listing, starting, polling, cancelling, and inspecting configured project tasks.
- Add the `task.run` capability, scoped by the manifest `tasks` name list.
- Add `TASK_NOT_FOUND`, `TASK_LIMIT`, and `TASK_START_FAILED` error codes with matching `ErrorKind` variants.
- Add `task_runner` re-exports.

## 0.12.0 - 2026-11-15

### Breaking

- Bump the SDK and WIT package to 0.12.0 (`kawi:plugin@0.12.0`).
- Components built against `kawi:plugin@0.11.0` must be rebuilt with this release.
- Process plugins remain on protocol minor 12. The new interfaces and host methods are available only to WebAssembly components.

### Added

- Add the `ui-overlay` interface for a floating styled text overlay with cursor, center, and corner anchors.
- Add `ui_overlay::open`, `update`, `wait`, and `close`. `wait` blocks for key, paste, and closed events and suspends the invocation timeout.
- Add the `ui-picker` interface for a native selection list with stable IDs, detail text, deprecated markers, and search.
- Add `ui_picker::pick`, which blocks until the user selects an item or cancels.
- Add the `ui.overlay` and `ui.picker` capabilities and the `OVERLAY_NOT_FOUND` error code with `ErrorKind::OverlayNotFound`.
- Add `ui_overlay` and `ui_picker` re-exports.

## 0.11.0 - 2026-11-15

### Breaking

- Bump the SDK and WIT package to 0.11.0 (`kawi:plugin@0.11.0`).
- Components built against `kawi:plugin@0.10.0` must be rebuilt with this release.
- The `callback` variant gains a `timer(timer-fired)` case. Update exhaustive matches in `on-callback`.
- Process plugins remain on protocol minor 12. The new interfaces, host methods, and timer callbacks are available only to WebAssembly components.

### Added

- Add the `editor-schedule` interface with one-shot and repeating timers, cancellation, and listing.
- Add the `editor-variables` interface for global, plugin, buffer, and window variables.
- Add the `options-write` interface for setting and resetting editor options.
- Add timer callbacks through `callback-handler.on-callback`.
- Add `editor_schedule`, `editor_variables`, and `options_write` re-exports.

## 0.10.0 - 2026-11-15

### Breaking

- Bump the SDK and WIT package to 0.10.0 (`kawi:plugin@0.10.0`).
- Components built against `kawi:plugin@0.9.0` must be rebuilt with this release.
- Add the exported `callback-handler` interface and its required `on-callback` function. Existing components must implement it.
- Process plugins remain on protocol minor 12. The new interfaces, host methods, and events are available only to WebAssembly components.

### Added

- Add the `editor-autocmds` interface for registering, removing, listing, and clearing asynchronous autocmds, plus `emit-user-event`.
- Add typed autocmd callback events so the host can invoke a registered plugin with the event payload after an event matches.
- Add the `window-created`, `window-closed`, and `language-changed` autocmd events. These events are not delivered through `on-event` in 0.10.
- Add the `user` autocmd event for host-emitted user events.
- Add the `editor_autocmds` re-export.

## 0.9.0 - 2026-11-15

### Breaking

- Bump the SDK and WIT package to 0.9.0 (`kawi:plugin@0.9.0`).
- Components built against `kawi:plugin@0.8.0` must be rebuilt with this release.
- Process plugins remain on protocol minor 12. The new interfaces and host methods are available only to WebAssembly components.

### Added

- Add the `editor-commands` interface for registering, unregistering, and listing runtime commands with aliases.
- Add the `editor-keymaps` interface for setting, removing, and listing runtime key bindings in normal, insert, and visual modes.
- Add `editor_commands` and `editor_keymaps` re-exports.
- Remove runtime commands and key bindings when a plugin stops, restarts, or is disabled.

## 0.8.0 - 2026-11-14

### Breaking

- Bump the SDK and WIT package to 0.8.0 (`kawi:plugin@0.8.0`).
- Components built against `kawi:plugin@0.7.0` must be rebuilt with this release.
- Process plugins remain on protocol minor 12. The new host methods and events are available only to WebAssembly components.

### Added

- Add `editor-buffers` and `editor-buffers-write` interfaces for listing, reading, opening, and editing buffers. `editor-buffers-write` is scoped by the manifest `editor.buffers.write` path list.
- Add the `editor-windows` interface for listing, inspecting, focusing, opening, and closing windows.
- Add the `editor-control` interface for setting the active buffer cursor, selection, and mode.
- Add the `options-read` interface for listing and reading editor options.
- Add `buffer-enter`, `buffer-leave`, `window-enter`, `window-leave`, `cursor-moved`, `selection-changed`, `focus-gained`, and `focus-lost` events.
- Add `BUFFER_NOT_FOUND`, `BUFFER_NOT_ACTIVE`, `WINDOW_NOT_FOUND`, `LAST_WINDOW`, `OPTION_NOT_FOUND`, and `MODE_NOT_SUPPORTED` error codes with matching `ErrorKind` variants.

## 0.7.0 - 2026-11-03

### Breaking

- Bump the SDK and WIT package to 0.7.0 (`kawi:plugin@0.7.0`).
- Components built against `kawi:plugin@0.6.0` must be rebuilt with this release.

### Added

- Add the `ui-panel` interface for opening, updating, focusing, and closing a read-only docked text panel.
- Add `ui_panel` re-exports with typed panel records and optional line styles.
- Add `PANEL_NOT_FOUND` and `ErrorKind::PanelNotFound` for panel ownership and lifetime errors.

## 0.6.0 - 2026-11-03

### Breaking

- Bump the SDK and WIT package to 0.6.0 (`kawi:plugin@0.6.0`).
- Components built against `kawi:plugin@0.5.0` must be rebuilt with this release.

### Added

- Add the `process-jobs` interface for opening, writing to, signaling, killing, polling, and inspecting long-running jobs.
- Add `process_jobs` re-exports with typed job events and status.
- Queue WASM job output and exit events for `process_jobs::poll` because WASM plugins are passive.

## 0.5.0 - 2026-11-01

### Breaking

- Bump the SDK and WIT package to 0.5.0 (`kawi:plugin@0.5.0`).
- Components built against `kawi:plugin@0.4.0` must be rebuilt with this release.
- Replace decoration style enums with manifest-declared decoration groups.

### Added

- Add named decoration groups for highlights, virtual text, and signs.
- Add theme overrides for plugin decoration groups with fill modes and text attributes.

## 0.4.0 - 2026-11-01

### Breaking

- Bump the SDK and WIT package to 0.4.0 (`kawi:plugin@0.4.0`).
- Components built against `kawi:plugin@0.3.0` must be rebuilt with this release.

### Added

- Add the `editor-decorations` interface for buffer highlights and virtual text.
- Add the `editor-signs` interface for gutter signs.
- Add the `ui-statusline` interface for status line segments.
- Re-export `editor_decorations`, `editor_signs`, and `ui_statusline`.

## 0.3.0 - 2026-11-01

### Breaking

- Bump the SDK and WIT package to 0.3.0 (`kawi:plugin@0.3.0`).
- Components built against `kawi:plugin@0.2.0` must be rebuilt with this release.

### Added

- Add the `ui-prompt` interface for text input, selection, and confirmation.
- Add the `ui-progress` interface for cancellable progress reporting.
- Add `ui_prompt` and `ui_progress` re-exports with typed prompt outcomes.
- Add the `UI_BUSY` error code and `ErrorKind::Busy`.

## 0.2.0 - 2026-11-01

### Breaking

- Bump the SDK and WIT package to 0.2.0 (`kawi:plugin@0.2.0`).
- Components built against `kawi:plugin@0.1.0` must be rebuilt with this release.

### Added

- Add the `editor-execute` interface for allowlisted built-in editor commands.
- Add `editor_execute` re-exports for command execution and discovery.
- Add the `config-read` interface for plugin settings.
- Add `config_read` re-exports for settings lookup.

## 0.1.0

- Initial public release.
- Versioned `kawi:plugin@0.1.0` bindings.
- UTF-8 position helpers.
- Stale-revision retry helper.
- Protocol error codes and error classification.
