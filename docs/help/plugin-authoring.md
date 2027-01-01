---
title = "Writing a WASM plugin"
aliases = ["wasm-plugin"]
related = ["plugins", "plugin-capabilities"]
---
# Writing a WASM plugin

WASM plugins run in a WebAssembly component with a versioned manifest. This guide covers creating, editing, testing, building, inspecting, running, publishing, and installing a Rust plugin. Plugins are experimental and the runtime is built by default.

The `kawi-plugin-sdk` crate re-exports the versioned WIT bindings and a small set of helpers. The current SDK crate version is 0.16.0, and it targets contract `kawi:plugin@0.16.0`. The crate and contract versions are separate: the SDK version tracks the Rust package release, while the contract version changes only with a WIT revision. The release workflow publishes the SDK on crates.io. It pins `wit-bindgen` 0.63.0. Components implement the async lifecycle exports and the exported `callback-handler.on-callback` function. The trim example and conformance suite build with the current SDK and contract and load the component under Wasmtime 50.0.5. A component built for a different WIT version fails before activation with an error naming the required and found versions and the rebuild step. Other languages work if they target the component model, but only Rust has an SDK and tested template today.

## Prerequisites

Install the WebAssembly target:

```sh
rustup target add wasm32-wasip2
```

Install the component linker required by the WASM build:

```sh
cargo install wasm-component-ld --version 0.5.31 --locked
```

The runtime is built by default, so a normal build can run, test, inspect, and develop plugins:

```sh
cargo install --path crates/kawi
```

A build with `--no-default-features` omits the runtime; `:plugin` commands that need it report that plugin support is unavailable. The plugin API remains Experimental. A contract revision ships with a new WIT minor and requires rebuilding components. An SDK-only release updates the Rust crate without changing contract files, so existing components keep loading.

The scaffold uses the crates.io SDK by default. Pass `--sdk-path` only when developing against an unreleased checkout.

## Scaffold

```sh
kawi plugin new hello-plugin
```

The command writes a crate with:

- `Cargo.toml` using `kawi-plugin-sdk`
- `src/lib.rs` implementing the plugin lifecycle
- `plugin.toml` declaring runtime, component, timeout, activation events, and commands
- `tests/hello.json` with a case for the generated command
- `build.sh` wrapping the build and hash step
- `.gitignore` for the local target directory

The generated plugin exposes a `hello` command and declares no host APIs. Its smoke case invokes `hello` and checks the returned greeting.

## Edit

Change the command implementation in `src/lib.rs` and update `tests/hello.json` to match the new behavior. The plugin returns an error for any command id other than `COMMAND_ID`; keep that constant and the `[[commands]]` entry in `plugin.toml` aligned.

When the plugin calls a host API, declare the matching capability under `[capabilities]` in `plugin.toml` and script the host call in the test case. The component's imports must stay within the declared capabilities.

The next sections test the change and rebuild the component.

## Test

`kawi plugin test` builds a plugin, loads its real manifest and component into a headless host, and runs every `tests/*.json` case.

```sh
kawi plugin test hello-plugin
kawi plugin test hello-plugin --no-build
```

With no directory it tests the current directory. The command builds by default. Use `--no-build` to test the manifest and component already on disk, including failure cases such as a bad hash or invalid component. Cases run once in file-name order, each in a separate plugin instance. The command stops at the first failure and exits nonzero. A failure prints the file, case, step, expected and actual values, plugin status, and recent logs.

Each case gets fresh temporary `$WORKSPACE`, `$CONFIG`, `$HOME`, and `$PLUGIN_DATA` directories. `$PLUGIN_DIR` points at the plugin project. Those variables resolve in arguments, payloads, replies, expectations, and request assertions.

Declared capabilities are granted at their manifest scopes, except `net.connect`, which is always denied. Each case is isolated; nothing from one case reaches another. The harness does not run the editor, supply editor state, start real processes, or open network connections. Scripted replies and job events stand in for those boundaries. The real loader, capability registry, component runtime, and invocation limits still run.

### Case files

A case is one JSON object in `tests/*.json`:

```json
{
  "name": "hello returns the plugin greeting",
  "steps": [
    {
      "invoke": "hello",
      "expect": { "ok": "hello from hello-plugin" }
    }
  ]
}
```

`steps` is required. `name`, `revoke`, and `replies` are optional. Without `name`, the file stem is used. Unknown fields are rejected before the plugin starts.

JSON values in commands, host calls, replies, and expectations use the host JSON encoding. For example, an `Argument::Text` value is `"("` and `Argument::Null` is `null`; structured WIT variants keep their tagged object shape. `kawi plugin api` lists host methods, events, and error codes.

`invoke` runs a command and waits for its result. `args` is optional and defaults to `null`. `expect` must contain exactly one of `ok` or `error`:

- `{ "ok": ... }` compares the result exactly.
- `{ "error": { "code": "CAPABILITY_DENIED" } }` checks the error code. A message or data field, when present, must match exactly.
- `{ "error": "PLUGIN_ERROR" }` and `{ "error": -32603 }` accept a code name or numeric code with any message and data.

A host request not covered by `replies` fails the step and returns `INTERNAL_ERROR` to the plugin. Leftover replies, unreleased holds, active handles, and unconsumed job events fail at the end of the case, which catches typos and stale scripts.

Use `start` with a `handle`, then `finish` to run a command that may wait for more input:

```json
{
  "replies": {
    "ui.message": [{ "hold": "send", "ok": null }]
  },
  "steps": [
    { "start": "notice", "handle": "notice" },
    { "release": "send" },
    { "finish": "notice", "expect": { "ok": null } }
  ]
}
```

A `replies` entry is a FIFO queue for one host method. Each reply has exactly one of `ok` or `error`. The optional `hold` key delays the reply until a `release` step names it. A command that reaches a held reply stays active; `release` completes the call and lets the command continue. Use `start` and `finish` for any flow that can wait. `invoke` fails if the command reaches a held reply. Releasing an unknown or already released hold fails, and `finish` fails while a hold is still pending.

Held and immediate replies share the same error shape:

```json
{
  "error": {
    "code": "PLUGIN_ERROR",
    "message": "greeting failed",
    "data": null
  }
}
```

An error with only a code uses the code's default message. Omitting `message` or `data` in an expected error skips that check.

### Requests

Add `requests` to any step to assert the host calls made during that step. The first step also includes activation calls.

```json
{
  "requests": [
    "ui.message",
    {
      "method": "ui.message",
      "params": { "message": "hello" },
      "denied": false
    }
  ]
}
```

An array asserts exact order and count. `{ "unordered": [...] }` asserts the same calls in any order. A string matches the method with any parameters. An object can add `params`, which matches only the listed fields, and `denied`, which checks whether the capability registry rejected the call. Arrays, scalars, and nested values must match exactly.

Unscripted calls are not asserted: they fail the step immediately and return `INTERNAL_ERROR`. Denied calls are recorded without consuming a scripted reply, so `denied: true` distinguishes "asked and was denied" from "never asked". Runtime `process.poll`, `process.status`, and `process.cancel` calls are served from job state and omitted from `requests`; `process.kill` is recorded like any other visible call.

### Capability denials

Revoke a declared capability to test the real denial path:

```json
{
  "name": "denied write is recorded",
  "revoke": ["editor.write"],
  "steps": [
    {
      "invoke": "replace",
      "expect": { "error": { "code": "CAPABILITY_DENIED" } },
      "requests": [{ "method": "editor.apply_edit", "denied": true }]
    }
  ]
}
```

`revoke` fails before startup if it names an undeclared capability. The host returns `CAPABILITY_DENIED` (`-32012`) and records the rejected request. Declared capabilities are otherwise granted at their manifest scopes. `net.connect` is always denied.

### Scripted jobs

A successful `process.open` or `process.open_background` reply registers a job. Reply with a job id as usual, then drive output and exit through `job` steps instead of scripting poll calls:

```json
{
  "replies": {
    "process.open_background": [{ "ok": { "job": 7 } }]
  },
  "steps": [
    {
      "invoke": "watch",
      "expect": { "ok": null },
      "requests": ["process.open_background"]
    },
    {
      "job": 7,
      "output": {
        "stream": "stdout",
        "data": "built\n",
        "truncated": false
      }
    },
    {
      "job": 7,
      "exit": { "state": "exited", "exit_code": 0, "signal": null }
    },
    {
      "callback": { "process-job": { "job": 7 } },
      "expect": "Queued"
    }
  ]
}
```

`output` accepts `stdout` or `stderr` and any string data. `exit` accepts `exited`, `killed`, or `failed`, with an integer or `null` exit code and signal. A running job's `process.kill` is handled from job state: it records the request, marks the job killed, and queues a killed exit event without a reply entry. The job's status and poll replies come from this state.

Job events are queued until the plugin polls or cancels them. Background jobs normally need a `process-job` callback so the plugin runs and drains them. Any job events left unconsumed at the end of the case fail the case.

### Events and callbacks

An `event` step delivers a lifecycle event to `on_event`:

```json
{
  "replies": { "ui.message": [{ "ok": null }] },
  "steps": [
    {
      "event": "buffer_changed",
      "payload": {
        "buffer": 1,
        "revision": 2,
        "previous_revision": 1,
        "origin": "user",
        "full_resync": false,
        "changes": []
      },
      "expect": "Queued",
      "requests": ["ui.message"]
    }
  ]
}
```

`payload` is optional and defaults to `null`. `expect` is the delivery outcome: `Queued`, `NotRunning`, `NotSubscribed`, `Denied`, or `Overflow`.

Use `callback` for autocmd, timer, and process-job callbacks:

```json
{
  "steps": [
    {
      "callback": {
        "autocmd": {
          "registration": 42,
          "event": "user",
          "payload": { "name": "custom", "payload": "data" }
        }
      },
      "expect": "Queued"
    },
    {
      "callback": {
        "timer": { "timer": 5, "payload": "tick" }
      },
      "expect": "Queued"
    }
  ]
}
```

The autocmd event must be valid for autocmds. `window_created`, `window_closed`, `language_changed`, and `user` are callback-only events and cannot be sent with `event`. Events and callbacks run only when no `start` invocation is active. Finish or release the invocation first; delivering one while an invocation handle is active fails the step.

### Limitations

- The harness tests WASM plugins only.
- It does not run the editor or create buffers, windows, keymaps, UI layout, editor state, or seeded workspace files. Tests supply the host replies the plugin depends on.
- It does not run real child processes or use the network. Scripted replies and job events replace those boundaries.
- It has no loops, general scripting, snapshots, property testing, or parallel case execution. Cases run sequentially and stop at the first failure.
- Events and callbacks cannot be delivered during an active invocation.
- A step that cannot settle within 10 seconds fails the case. Load failures, timeouts, and traps are reported as harness failures, not values matched by `expect.error`.
- The repository conformance suite remains responsible for runtime enforcement of real processes, network, memory, stack, and isolation limits.

### Unit tests and contract tests

Keep pure logic in regular Rust functions and test it with `cargo test`. Parsing, formatting, path math, candidate filtering, retry decisions, and similar calculations do not need a headless host. Unit tests run faster and fail with normal Rust assertions.

Use `kawi plugin test` at the contract boundary: manifest and component loading, activation, command exports, JSON argument and result encoding, capability declarations and denials, host request shapes, held interactive flows, job output and exit, events, callbacks, and plugin error mapping. Start with the generated smoke case and add focused cases for behavior the plugin owns. Do not use the harness to reimplement the editor or every host method; Kawi's conformance tests cover the host implementation and sandbox.

## Build

```sh
kawi plugin build hello-plugin
```

The command runs:

```sh
cargo build --release --target wasm32-wasip2
```

It copies the component to the path in `plugin.toml`, computes SHA-256 over the component bytes, and rewrites `sha256`. Do not copy the hash by hand. A hand-copied hash is the most common authoring error.

`build.sh` is a thin wrapper around the same command.

## Inspect and run locally

Inspect the manifest and component imports before running the plugin:

```sh
kawi plugin inspect hello-plugin
```

The output lists the declared host APIs and the component imports. Imports must be a subset of the declarations. A component that imports `kawi:plugin/editor-read` must declare `editor.read`, even if it never calls the import.

Copy the plugin directory into the development plugin directory:

```sh
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/kawi/plugins"
cp -r hello-plugin "${XDG_CONFIG_HOME:-$HOME/.config}/kawi/plugins/"
```

Start Kawi. It prints a development plugin warning and marks the plugin as `development` in `:plugin list`.

The default development plugin directory is `$XDG_CONFIG_HOME/kawi/plugins`. Plugin commands are namespaced by plugin name. The scaffold command is:

```vim
:hello-plugin.hello
```

For the bundled WASM trim example, run `:trim.trim` or the configured keybinding.

Development plugins are not managed by `:plugin install`, `:plugin update`, `:plugin disable`, or `:plugin remove`. Edit or remove them directly.

## Publish a release

Managed installation expects a GitHub release. The release tag must be an annotated tag signed with a key registered to your GitHub account, and the release commit must contain `plugin.toml` at the repository root. The release must include the component as an asset whose file name matches the manifest `component` file name.

Sign the tag before publishing the release:

```sh
git tag -s v0.1.0 -m "v0.1.0"
git push origin v0.1.0
```

Create the GitHub release from that existing tag. GitHub must show the tag as Verified. Lightweight tags and signatures GitHub cannot verify are rejected.

```toml
name = "hello-plugin"
version = "0.1.0"
protocol = 1
runtime = "wasm"
component = "hello-plugin.wasm"
sha256 = "sha256:..."
```

Attach `hello-plugin.wasm` to the release. Kawi verifies the signed tag, downloads that asset, checks it against `sha256`, and validates the component imports before installing.

A plugin author does not need to publish a registry entry. The repository is the package identity, and the release tag or commit is the version.

## Install

For a released plugin:

```vim
:plugin install owner/repo
:plugin install owner/repo@v0.1.0
```

Kawi resolves the signed release, reads the manifest, checks the API version, and shows one confirmation with the repository, author, commit, signer, API version, checksum, and declared host APIs. Enter installs and enables the plugin. The commit, checksum, and signer are pinned in `$XDG_CONFIG_HOME/kawi/plugins.lock`.

There is no grant step. Installing the plugin is the trust decision. Declared host APIs are enabled automatically.

## Plugin storage

Persistent plugin files live outside the installed code directory:

- Managed plugins: `$XDG_DATA_HOME/kawi/plugin-data/<name>`
- Development plugins: `$XDG_DATA_HOME/kawi/plugin-data-dev/<name>`

Use `$PLUGIN_DATA` in `fs.read`, `fs.write`, and `editor.buffers.write` paths:

```toml
[capabilities]
"fs.read" = { paths = ["$PLUGIN_DATA/config"] }
"fs.write" = { paths = ["$PLUGIN_DATA/cache"] }
```

The data root is not preopened or granted implicitly. WASI filesystem access and child-process access still require an explicit path declaration under `$PLUGIN_DATA`, and the same containment, canonicalization, and sandbox rules apply. Kawi creates the private directory with user-only permissions when first used. Disable, enable, restart, reload, and update preserve plugin data; update replaces code only. Uninstall confirms the code, lockfile entry, settings, and private data and removes them together. Development plugin data is user-managed and is not removed by `:plugin` commands.

Kawi enforces no per-plugin storage quota; host filesystem capacity is the bound. Plugin data is plain files readable by the user's processes, not a secret store. Do not store credentials or other secrets there.

## Host API declarations

- `[capabilities]` in `plugin.toml` declares the host APIs the component uses. A component must declare every interface it imports, except `config-read`, which needs no declaration.
- Kawi enables every declared API for a managed plugin. Declarations are a compatibility and audit surface, not a per-capability grant. Buffer listing and reading use `editor.buffers`; opening files and editing a path buffer use the path-scoped `editor.buffers.write`. Owned scratch buffers use the same capability and stay editable without a path. Window operations use `editor.windows`, cursor and selection control use `editor.control`, option reads use `options.read`, and option changes use `options.write`.
- `capabilities` on a command is an optional invocation gate. It must be a subset of `[capabilities]`.
- `editor.execute` is scoped by an explicit `commands` allowlist. Declare it with `"editor.execute" = { commands = ["edit.format", "file.save"] }`.
- `process.spawn` is scoped by an explicit `commands` allowlist. Declare it with `"process.spawn" = { commands = ["git", "rg"] }`. The listed executables are trusted; they run without an OS process sandbox on macOS.
- `task.run` is scoped by an explicit `tasks` allowlist. Declare it with `"task.run" = { tasks = ["check", "test"] }`.
- Settings are declared with `[settings.<name>]` tables. The `config-read` interface needs no capability declaration because it only reads the plugin's own namespace.
- `editor.commands` enables runtime command registration; `editor.keymaps` enables runtime key bindings. Both are WebAssembly-only, namespaced to the plugin, and cleared when it stops.
- `editor.decorations` enables highlights, virtual text, and gutter signs. `ui.statusline` enables status line segments.
- A component that imports an undeclared interface is rejected before it runs.
- A denied host call returns `Error` with code `-32012`, a message, and the API name. Handle it by reporting a useful message or stopping the operation.
- On update, Kawi prompts only when the declared API surface grows. The prompt shows the new commit and the added or widened APIs.

## Runtime commands and keymaps

Declare the APIs and register during `init`:

```toml
[capabilities]
"editor.commands" = true
"editor.keymaps" = true
```

```rust
use kawi_plugin_sdk::{editor_commands, editor_keymaps};

let command = editor_commands::register(&editor_commands::CommandSpec {
    id: "greet".to_string(),
    title: "Greet".to_string(),
    description: Some("Greet the editor".to_string()),
    aliases: vec!["hello".to_string()],
})?;
editor_keymaps::set(&editor_keymaps::KeymapSpec {
    mode: editor_keymaps::KeyMode::Normal,
    keys: "<leader>pg".to_string(),
    command: command.name,
    description: Some("Greet".to_string()),
})?;
```

The returned name is namespaced, so `greet` becomes `<plugin>.greet`. Aliases are global and must not collide. Runtime commands receive trailing command-line text as one `Text` argument. `editor_commands::unregister` removes the command and any bindings that target it. Kawi clears both on stop, restart, and disable.

## Interactive UI

Declare the UI APIs in `plugin.toml`:

```toml
[capabilities]
"ui.prompt" = true
"ui.progress" = true
"ui.panel" = true
"ui.overlay" = true
"ui.picker" = true
```

Prompts are async, suspend the invocation timeout until the user responds, and return `PromptOutcome`:

```rust
use kawi_plugin_sdk::types::{Argument, Error, PromptOutcome};
use kawi_plugin_sdk::{ui_message, ui_prompt, INVALID_PARAMS};

let outcome = ui_prompt::input("Name", Some("Ada"), None, Some(64)).await?;
match outcome {
    PromptOutcome::Text(value) => ui_message::message(&value)?,
    PromptOutcome::Canceled => return Ok(Argument::Null),
    _ => return Err(Error {
        code: INVALID_PARAMS,
        message: "unexpected prompt outcome".to_string(),
        capability: None,
    }),
}
```

`ui_prompt::select` takes a title, a non-empty list of unique options, and an optional initial index. `ui_prompt::confirm` takes a title and an optional message. Each prompt returns `text`, `selected`, `confirmed`, or `canceled`. Prompts from different plugins coexist in a bounded foreground queue. A request that cannot enter the queue returns `UI_LIMIT`. Only the focused request receives input.

Progress is reported with `ui_progress::start`, `ui_progress::update`, and `ui_progress::finish`:

```rust
use kawi_plugin_sdk::ui_progress;

let id = ui_progress::start("Indexing", Some("src/main.rs"), Some(0.0))?;
for (step, path) in paths.iter().enumerate() {
    if ui_progress::update(id, Some(path.as_str()), Some(step as f32 / paths.len() as f32))? {
        break;
    }
}
ui_progress::finish(id)?;
```

`ui_progress::update` returns `true` after the user cancels. Stop promptly and call `ui_progress::finish`. Progress items from different plugins coexist and are owned by their creating plugin. Prompt, picker, and overlay waits suspend `timeout_ms`; progress calls count against it. Users cancel with `:plugin cancel` or a key binding for `plugin.cancel`.

## Panels

Panels render read-only, styled text above the task panel:

```rust
use kawi_plugin_sdk::types::DecorationStyle;
use kawi_plugin_sdk::ui_panel;

let panel = ui_panel::open(&ui_panel::OpenParams {
    title: "Index".to_string(),
    status: Some("building".to_string()),
    height: Some(8),
    focus: true,
    lines: vec![ui_panel::PanelLine {
        text: "src/main.rs".to_string(),
        style: Some(DecorationStyle::Success),
    }],
})?;
ui_panel::update(&ui_panel::UpdateParams {
    panel: panel.panel,
    title: None,
    status: Some("complete".to_string()),
    height: None,
    lines: None,
})?;
ui_panel::close(panel.panel)?;
```

Panels from different plugins coexist within the UI handle and dock limits. Each plugin may update only its own panels, and only one panel is focused at a time. The host owns focus, layout, scrolling, and closing. While focused, `Esc` returns focus to the editor and `q` closes the panel. The panel reserves at least four editor rows and hides when the editor is too small. The `plugin.panel` command toggles focus for the active panel, and `:plugin panel close` closes it. There is no raw key input API.

## Overlays and pickers

An overlay is a floating text surface for completion menus, quick fixes, and other transient lists. It receives raw key and paste events while focused, so the plugin can implement its own navigation:

```rust
use kawi_plugin_sdk::{ui_message, ui_overlay};

let overlay = ui_overlay::open(&ui_overlay::OverlayOpenParams {
    title: "Quick fix".to_string(),
    status: Some("Enter accepts, Esc closes".to_string()),
    anchor: ui_overlay::OverlayAnchor::Cursor,
    width: Some(60),
    height: Some(8),
    focus: true,
    selected: Some(0),
    scroll: None,
    lines: vec![ui_overlay::OverlayLine {
        spans: vec![ui_overlay::OverlaySpan {
            text: "Replace with the suggested fix".to_string(),
            style: None,
        }],
    }],
})?;

loop {
    match ui_overlay::wait(overlay.overlay).await? {
        ui_overlay::OverlayEvent::Key(event) => {
            if matches!(event.key, ui_overlay::Key::Enter) {
                break;
            }
        }
        ui_overlay::OverlayEvent::Paste(text) => {
            ui_message::message(&format!("pasted {text}"))?;
        }
        ui_overlay::OverlayEvent::Closed(_) => break,
    }
}
```

`ui_overlay::update` replaces supplied fields and preserves omitted ones. Use it to move the selection, change the status, or replace the lines. `Esc` and `Ctrl+C` close with `Escape`; `:` closes with `Command` and opens command mode; a click outside closes with `FocusLost`; `ui_overlay::close` closes with `Plugin` and queues a close event. Overlays from different plugins coexist within the UI limits; a prompt or picker shares the foreground focus queue with focused overlays.

A picker uses the editor's native list and search instead of a custom overlay:

```rust
use kawi_plugin_sdk::ui_picker;

let outcome = ui_picker::pick(&ui_picker::PickerParams {
    title: "Symbols".to_string(),
    items: vec![ui_picker::PickerItem {
        id: "main".to_string(),
        label: "fn main()".to_string(),
        detail: Some("src/main.rs:1".to_string()),
        deprecated: false,
    }],
    selected: Some(0),
})
.await?;

match outcome {
    ui_picker::PickerOutcome::Selected(id) => ui_message::message(&format!("selected {id}"))?,
    ui_picker::PickerOutcome::Canceled => {}
}
```

These async calls suspend `timeout_ms` until the user responds or an overlay event arrives. A prompt, picker, and overlay share one bounded foreground focus queue; a request waits its turn, and exceeding the queue limit returns `UI_LIMIT`.

## Visual customization

Declare the visual APIs and the decoration groups in `plugin.toml`:

```toml
[capabilities]
"editor.decorations" = true
"ui.statusline" = true

[[decorations]]
id = "todo"
color = "info"
fill = "both"
italic = true

[[decorations]]
id = "todo_text"
color = "info"
fill = "foreground"
italic = true
```

Group IDs are local to the plugin. They use lowercase letters, digits, hyphens, and underscores, and may not use the built-in style names `accent`, `info`, `success`, `warning`, `error`, or `muted`. `color` selects the semantic base color. `fill` accepts `both`, `foreground`, or `background`. `hidden`, `bold`, `italic`, and `underline` set text attributes. Hidden text is revealed when the cursor is on it.

`editor_decorations::set` replaces every decoration the plugin published for one buffer and revision:

```rust
use kawi_plugin_sdk::editor_decorations;
use kawi_plugin_sdk::types::{Decoration, Highlight, Position, VirtualText};

let decorations = vec![
    Decoration::Highlight(Highlight {
        start: Position { line: 0, byte_column: 0 },
        end: Position { line: 0, byte_column: 4 },
        group: "todo".to_string(),
    }),
    Decoration::VirtualText(VirtualText {
        line: 0,
        text: "indexed".to_string(),
        group: "todo_text".to_string(),
    }),
];
editor_decorations::set(state.buffer, state.revision, &decorations)?;
```

`editor_signs::set` publishes gutter signs. A sign must occupy exactly one terminal cell:

```rust
use kawi_plugin_sdk::editor_signs;

let signs = vec![kawi_plugin_sdk::editor_signs::Sign {
    line: 0,
    text: "!".to_string(),
    group: "todo".to_string(),
}];
editor_signs::set(state.buffer, state.revision, &signs)?;
```

Themes customize a group without changing the plugin:

```toml
[plugin_decorations.markers.todo]
foreground = "#10171a"
background = "#6ed0f0"
fill = "both"
italic = true

[plugin_decorations.markers.todo_text]
foreground = "#6ed0f0"
fill = "foreground"
italic = true
```

Theme overrides apply only to declared groups. Colors may use hex values or palette names. A theme may override colors, fill, and attributes independently.

`ui_statusline::set` replaces the plugin's status line segments. They appear where the `plugins` element is placed in `[ui.statusline]`:

```rust
use kawi_plugin_sdk::ui_statusline;

let segments = vec![ui_statusline::StatuslineSegment {
    text: "indexed".to_string(),
    style: kawi_plugin_sdk::types::DecorationStyle::Success,
    priority: 10,
}];
ui_statusline::set(&segments)?;
```

Decorations are data. The host owns colors, layout, and rendering. They remain until the plugin replaces them, the buffer closes, or the plugin stops, so publish again after a `buffer_changed` event to keep positions current. Diagnostics outrank plugin signs, and plugin signs outrank Git signs. Themes remain separate data packages and are not part of the executable plugin API.

## Autocmds

Declare `editor.autocmds` and implement the exported callback handler. Registration is asynchronous: the callback runs later on the plugin worker.

```rust
use kawi_plugin_sdk::editor_autocmds::{self, AutocmdSpec};
use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, CallbackEvent, Guest as CallbackGuest,
};
use kawi_plugin_sdk::types::Error;

impl CallbackGuest for Plugin {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        let Callback::Autocmd(callback) = callback else {
            return Ok(());
        };
        match callback.event {
            CallbackEvent::Legacy(event) => handle_event(event),
            CallbackEvent::User(event) => handle_user_event(event),
            _ => {}
        }
        Ok(())
    }
}

fn register_saved() -> Result<(), Error> {
    editor_autocmds::register(&AutocmdSpec {
        event: "file_saved".to_string(),
        pattern: Some("*.rs".to_string()),
        buffer: None,
        once: false,
    })?;
    Ok(())
}
```

An autocmd can register only for events allowed by the plugin's other capabilities. The `user` event needs `editor.autocmds`; buffer and language events need `editor.read`; window events need `editor.windows`. The `window_created`, `window_closed`, `language_changed`, and `user` events are delivered to autocmd callbacks but not to `on_event`.

## Timers

Declare `editor.schedule` to create one-shot and repeating timers. Timers fire asynchronously and arrive through the same `callback-handler.on-callback` export as autocmds.

```rust
use kawi_plugin_sdk::editor_schedule;

editor_schedule::after(250, Some("save"))?;
let timer = editor_schedule::every(5_000, Some("tick"))?;
editor_schedule::cancel(timer)?;
```

`after` accepts a delay from 0 ms to 24 hours. `every` accepts an interval from 10 ms to 24 hours. A payload is at most 4096 bytes. Each plugin can hold 64 timers; repeating timers coalesce missed ticks instead of queueing a backlog.

```rust
use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, Guest as CallbackGuest,
};
use kawi_plugin_sdk::types::{Error, TimerFired};

impl CallbackGuest for Plugin {
    async fn on_callback(callback: Callback) -> Result<(), Error> {
        let Callback::Timer(TimerFired { timer, payload }) = callback else {
            return Ok(());
        };
        handle_timer(timer, payload.unwrap_or_default());
        Ok(())
    }
}
```

Timers are cleared when the plugin stops, restarts, or is disabled. A callback that overruns the plugin timeout is treated like any other callback failure.

## Variables

Declare `editor.variables` to store scalar values in global, plugin, buffer, and window scopes. Values are booleans, 64-bit integers, floats, or text; arrays and objects are rejected.

```rust
use kawi_plugin_sdk::editor_variables::{self, VariableTarget};
use kawi_plugin_sdk::types::{Argument, VariableScope};

let target = VariableTarget {
    scope: VariableScope::Plugin,
    buffer: None,
    window: None,
};
editor_variables::set(target, "indexed", &Argument::Integer(42))?;
let value = editor_variables::get(target, "indexed")?;
let variables = editor_variables::list_variables(target)?;
editor_variables::delete(target, "indexed")?;
```

Buffer and window targets require the corresponding id. Global and plugin targets reject ids. Keys are at most 128 bytes and values at most 4096 bytes when serialized. Limits are 1024 global variables, 256 plugin variables, 256 per buffer, and 256 per window. Buffer variables are removed when the buffer closes and window variables when the window closes; plugin variables are removed when the plugin stops.

## Options

Declare `options.write` to set or reset editor options. The option registry validates the value and scope as it does for `:set`, and the result describes the option after the change.

```rust
use kawi_plugin_sdk::options_write;
use kawi_plugin_sdk::types::Argument;

let info = options_write::set("number", &Argument::Boolean(false))?;
let info = options_write::reset("number")?;
```

`options.set` accepts booleans, integers, and text. Floats, arrays, objects, and null are rejected. Aliases resolve to the canonical option. `options.write` does not imply `options.read`; declare both when the plugin also lists or reads options.

## Project tasks

`task.run` lets a component run tasks configured in the project `tasks.toml` or the global task file. Declare the exact task names:

```toml
[capabilities]
"task.run" = { tasks = ["check", "test"] }
```

The component calls `task_runner::list_tasks`, async `start`, `status`, and `cancel`. `start` returns the started task, an ordered event stream, and a terminal future. Consume the stream while the task runs and await the future for its final status:

```rust
use kawi_plugin_sdk::task_runner::{self, TaskEvent};

let _tasks = task_runner::list_tasks()?;
let (_started, mut stream, future) = task_runner::start("check".to_string()).await?;
while let Some(event) = stream.next().await {
    match event {
        TaskEvent::Output(line) => { /* line.channel, line.line */ }
        TaskEvent::Finding(finding) => { /* finding.path, line, column, severity */ }
    }
}
let status = future.await?;
```

A task outside the declared scope returns `-32012`. A declared name that is not configured returns `-32062`. Four tasks may run at once; a fifth returns `-32063`. A failed spawn returns `-32064`. Output lines are capped at 4096 bytes. Event buffers are bounded and apply backpressure to slow consumers rather than dropping events. Dropping the event stream requests cancellation, `cancel` stops a running task gracefully, and finished tasks remain queryable for 300 seconds. Task definitions are configured by the user and run outside the plugin process sandbox.

## Settings

Declare settings in `plugin.toml`:

```toml
[settings.max_items]
type = "integer"
default = 10
description = "Maximum number of items"
minimum = 1
maximum = 100

[settings.mode]
type = "string"
default = "auto"
description = "Display mode"
enum = ["auto", "light", "dark"]
```

Supported types are `boolean`, `integer`, `number`, and `string`. `enum` is available for strings. `minimum` and `maximum` are available for integers and numbers. Defaults must match the type and satisfy the constraints.

Users override settings in `$XDG_CONFIG_HOME/kawi/plugins.toml`:

```toml
[hello-plugin]
max_items = 25
mode = "dark"
```

Users can edit them through `:plugin settings hello-plugin`. The editor shows the declared type, default, choices, and range, validates each change, and preserves comments and unrelated tables in `plugins.toml`. Boolean settings toggle on Enter, enumerated strings open a choice picker, and other values use a text prompt. Ctrl+R removes the user override and restores the default.

Read them through the SDK:

```rust
use kawi_plugin_sdk::{config_read, types::SettingValue};

let max_items = match config_read::get("max_items")? {
    Some(SettingValue::Integer(value)) => value,
    _ => 10,
};
let all = config_read::get_all()?;
```

`config_read::get` returns `None` for an unknown key. `config_read::get_all` returns settings sorted by key.

## Contract details

- Positions use zero-based lines and UTF-8 byte columns, not character columns. A multibyte codepoint advances the byte column by its encoded length. Use `kawi_plugin_sdk::position_at` and `byte_offset` instead of counting characters.
- `editor.get_state` returns a revision. Pass that revision to `editor.apply_edit`. A stale revision returns code `-32010`.
- `editor_read::get_lines` and `editor_buffers::get_lines` return a bounded page of lines without copying the full buffer. Lines omit their terminators, `start_line` is zero-based, and a start at or past the end returns an empty range. Each call accepts at most 10000 lines and its response stays within the host response limit. Check the returned buffer and revision before using the lines.
- `kawi_plugin_sdk::apply_edit_with_retry` fetches fresh state, rebuilds edits, and retries a bounded number of times. Declare `editor.read` and `editor.write` to use it.
- `editor_execute::list_commands` returns only commands in the allowlist. `editor_execute::execute` runs a canonical built-in command. Plugin-defined commands, `keys.send`, and commands that require arguments are rejected. The editor runs the command before the host call returns.
- `config_read::get` returns one effective setting value as `option<setting-value>`. `config_read::get_all` returns every effective setting. Values come from the manifest defaults overlaid with the user's `plugins.toml`. Invalid user values fall back to their defaults and are logged. Kawi reads the file on demand, so changes apply on the next call without restarting the plugin.
- `buffer_changed` includes an origin. Kawi excludes your own edits, so do not filter by origin to avoid loops. A `mixed` origin includes your own edit or changes from several sources; resync when `full_resync` is true.
- The editor coalesces and orders events. A `file_saved` event is a good trigger for a full-buffer operation such as trim.
- Diagnostics accept at most 1000 items per buffer. Each message is at most 4096 bytes and each code is at most 256 bytes.
- The invocation budget defaults to 5 seconds and can be set from 100 ms to 60 seconds with `timeout_ms`. A timeout traps the call and counts toward restart backoff.
- WebAssembly threads are not enabled. Do not start threads or rely on shared memory.
- There is no ambient network access. `net.connect` is deny by default and WASI sockets are the only network surface.
- Network limits are 64 simultaneous TCP connections, 8 MiB inbound and 8 MiB outbound per connection, and 64 MiB shared per session. A session that exceeds a cap gets a short read or a closed write, not an unbounded allocation.
- WASI filesystem access is scoped by declared `fs.read` and `fs.write` paths. The component can only see preopened paths inside those scopes. Preopens are directories; a file path is skipped with a log line. `$PLUGIN_DATA` resolves to the plugin's private data directory, is not preopened implicitly, and still requires an explicit path declaration.

## Real edit example

`examples/wasm-trim` is the reference for a real edit. It reads state with `editor.get_state`, computes zero-based line and UTF-8 byte-column edits, and calls `apply_edit_with_retry`. The helper retries a stale revision twice, refuses to continue when the buffer identity changes, and returns `STALE_REVISION` after the retry budget. Report that error instead of applying the edits to a new buffer.

## Troubleshooting

### The component targets a different plugin contract

The error names the required contract, the contract the component targets, and the rebuild step. Use an SDK release for the required contract, rebuild the component, and publish a new release. If the required contract is newer than the installed Kawi, update Kawi first.

### The manifest does not load

The error names `plugin.toml` and the field that failed, including malformed TOML, an unsupported protocol, a duplicate plugin name, or a command capability that is not declared. Fix the named field, then run `kawi plugin inspect <dir>` or `kawi plugin test <dir> --no-build` to confirm the manifest loads. A missing `component` or `sha256` field names the field and the next step.

### The component is missing or invalid

Run `kawi plugin build <dir>`. The build sets `component` to the project component path and writes `sha256`. If the error says the file is not a WebAssembly component, build for `wasm32-wasip2` with the component linker installed as described in Prerequisites. If the error says the component is larger than the limit, reduce the component size.

### The component imports an API that is not declared

The runtime refuses the component with a message naming the unauthorized imports and the action to take. Add the matching capabilities under `[capabilities]` in `plugin.toml`, or remove the imports, then rebuild and publish a new release.

### The component hash does not match

The error shows the expected and computed hashes. Run `kawi plugin build <dir>` again. Do not edit `sha256` manually. For a managed plugin, publish a new release and run `:plugin update`. For a development plugin, run `:plugin restart <name>`.

### The plugin times out

The invocation exceeded `timeout_ms`, which defaults to 5000 milliseconds and accepts 100 to 60000. Raise `timeout_ms` in `plugin.toml` for work that legitimately takes longer, or return from the handler sooner. Rebuild and restart the plugin after changing the manifest.

### The plugin is disabled

Fix the error reported above the disabled status. Then run `:plugin restart <name>` for a development plugin, or `:plugin update` for a managed plugin after publishing the fix. A plugin disabled by a load error, hash mismatch, or invalid component does not restart until the cause is fixed.

### The release tag is not signed

Kawi requires an annotated tag signed with a key registered to your GitHub account. Create one with `git tag -s <tag> -m <message>`, push it, and publish the release from that existing tag. Open the tag on GitHub and confirm it shows Verified. If GitHub reports an unknown key, add the signing key to your GitHub account and create a new tag.

### The plugin traps or stays in backoff

Open `:plugin logs <name>`. A trap is reported with the WebAssembly error and a reminder to rebuild after fixing it. Repeated traps increase restart backoff. Fix the trap rather than lowering the timeout.

### A host call is denied

A denied call returns `-32012`. The component tried to use an interface it did not declare or a host method outside the declared API. The log names the capability and says to declare it under `[capabilities]` in `plugin.toml` or remove the call. Add the declaration and publish a new release, or remove the call.

## Honest scope

The Rust SDK and template are the supported authoring path. Any language that can produce a component targeting `kawi:plugin@0.16.0` can work, but it must provide its own async bindings, UTF-8 position handling, stale-revision retry, and error mapping. The conformance suite is the source of truth for behavior across runtimes.
