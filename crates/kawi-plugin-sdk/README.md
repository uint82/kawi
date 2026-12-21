# kawi-plugin-sdk

Rust SDK for Kawi WebAssembly plugins. It re-exports the versioned `kawi:plugin@0.14.0` WIT bindings and provides helpers for UTF-8 positions, stale-revision retries, and protocol error codes.

## Install

```toml
[dependencies]
kawi-plugin-sdk = "0.14.1"
```

The SDK requires Rust 1.98 or newer and the `wasm32-wasip2` target. The SDK crate version and `kawi:plugin` contract version are independent. An SDK-only release keeps the contract unchanged, so existing components load without a rebuild. A contract revision changes the WIT namespace and requires rebuilding components built against an earlier `kawi:plugin` package.

## Example

```rust
use kawi_plugin_sdk::exports::kawi::plugin::callback_handler::{
    Callback, Guest as CallbackGuest,
};
use kawi_plugin_sdk::exports::kawi::plugin::lifecycle::Guest;
use kawi_plugin_sdk::types::{Argument, Error, Event};
use kawi_plugin_sdk::INVALID_PARAMS;

const COMMAND_ID: &str = "hello";

struct Plugin;

impl Guest for Plugin {
    async fn init(_host_protocol: u32) -> Result<(), Error> {
        Ok(())
    }

    async fn invoke_command(id: String, _args: Vec<Argument>) -> Result<Argument, Error> {
        if id != COMMAND_ID {
            return Err(Error {
                code: INVALID_PARAMS,
                message: "unknown command".to_string(),
                capability: None,
            });
        }
        Ok(Argument::Text("hello".to_string()))
    }

    async fn on_event(_event: Event) {}
}

impl CallbackGuest for Plugin {
    async fn on_callback(_callback: Callback) -> Result<(), Error> {
        Ok(())
    }
}

kawi_plugin_sdk::export!(Plugin);
```

## Composition

Declare an explicit command allowlist in `plugin.toml`:

```toml
[capabilities]
"editor.execute" = { commands = ["edit.format", "file.save"] }
```

The `editor_execute` module exposes `execute` and `list_commands`. The allowlist uses canonical command IDs, and the host checks every call before running the command.

## Settings

Declare plugin settings in `plugin.toml`:

```toml
[settings.max_items]
type = "integer"
default = 10
minimum = 1
maximum = 100

[settings.mode]
type = "string"
default = "auto"
enum = ["auto", "light", "dark"]
```

Users override them in `$XDG_CONFIG_HOME/kawi/plugins.toml`:

```toml
[example]
max_items = 25
mode = "dark"
```

The `config_read` module exposes `get` and `get_all`. Settings are namespaced to the plugin and are available without a capability declaration. Invalid values fall back to the manifest default and are logged. The host reads the file on demand, so changes apply without restarting the plugin.

## Plugin data

Managed plugins store persistent files under `$XDG_DATA_HOME/kawi/plugin-data/<name>` and development plugins under `$XDG_DATA_HOME/kawi/plugin-data-dev/<name>`. Declare the paths the plugin uses under `$PLUGIN_DATA` with `fs.read` or `fs.write`:

```toml
[capabilities]
"fs.read" = { paths = ["$PLUGIN_DATA/config"] }
"fs.write" = { paths = ["$PLUGIN_DATA/cache"] }
```

`$PLUGIN_DATA` is not preopened or granted implicitly, and accessing it uses the same capability and sandbox rules as other paths. Kawi creates the private root with user-only permissions when it is first used. Disable, enable, restart, reload, and update preserve plugin data; uninstall removes it after confirmation. Kawi does not enforce a storage quota. Plugin data is plain files readable by the user's processes, not a secret store. Do not store credentials or other secrets there.

## Interactive UI

Declare the matching capabilities in `plugin.toml`:

```toml
[capabilities]
"ui.prompt" = true
"ui.progress" = true
```

The `ui_prompt` module exposes async `input`, `select`, and `confirm` calls. Each call suspends the invocation timeout until the user responds and returns a prompt outcome:

```rust
use kawi_plugin_sdk::types::PromptOutcome;
use kawi_plugin_sdk::ui_prompt;

let outcome = ui_prompt::confirm("Delete file?", None).await?;
if outcome == PromptOutcome::Confirmed(true) {
}
```

The `ui_progress` module exposes `start`, `update`, and `finish`. `update` returns `true` after the user cancels the operation. Call `finish` for every started progress. Progress calls remain bounded by `timeout_ms`.

## Panels

Declare `ui.panel` in `plugin.toml` and use `ui_panel` to publish a read-only text panel:

```rust
use kawi_plugin_sdk::ui_panel;

let panel = ui_panel::open(&ui_panel::OpenParams {
    title: "Index".to_string(),
    status: Some("building".to_string()),
    height: Some(8),
    focus: true,
    lines: vec![ui_panel::PanelLine {
        text: "src/main.rs".to_string(),
        style: None,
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

Panels from different plugins coexist within the UI handle and layout limits. Each plugin may update only its own panels, and only one panel is focused at a time. The host owns focus, layout, scrolling, and closing. Panel content is limited to 1000 lines, 4096 bytes per line, 1 MiB total, a 256-byte title, and a 256-byte status. There is no raw key input API.

## Process jobs

Declare `process.spawn` in `plugin.toml` and use `process_jobs` to open long-running jobs:

```rust
use kawi_plugin_sdk::process_jobs::{self, JobEvent, JobStream, OpenParams, StdinMode};

let (job, mut stream, future) = process_jobs::open(OpenParams {
    command: "git".to_string(),
    args: vec!["status".to_string()],
    cwd: None,
    env: Vec::new(),
    stdin: StdinMode::Null,
})
.await?;

while let Some(event) = stream.next().await {
    if let JobEvent::Output(output) = event {
        match output.channel {
            JobStream::Stdout => print!("{}", output.data),
            JobStream::Stderr => eprint!("{}", output.data),
        }
    }
}
let status = future.await?;
```

The `process_jobs` module exposes async `open`, plus `write`, `close_stdin`, `signal`, `kill`, and `status`. `open` returns the job ID, an ordered event stream, and a terminal future. Output events stop before the terminal future resolves. Stream buffers are bounded, so a slow consumer applies backpressure instead of dropping output. Dropping the event stream requests cancellation; `kill` forces termination. Non-interactive host calls stay within the invocation timeout.

## Project tasks

Declare the task names in `plugin.toml` and use `task_runner` to list and run configured project tasks:

```toml
[capabilities]
"task.run" = { tasks = ["check", "test"] }
```

```rust
use kawi_plugin_sdk::task_runner::{self, TaskEvent};

let _tasks = task_runner::list_tasks()?;
let (started, mut stream, future) = task_runner::start("check".to_string()).await?;
while let Some(event) = stream.next().await {
    match event {
        TaskEvent::Output(output) => println!("{}", output.line),
        TaskEvent::Finding(finding) => {
            println!("{}:{}: {}", finding.path, finding.line, finding.message)
        }
    }
}
let status = future.await?;
```

The module exposes `list_tasks`, async `start`, `status`, and `cancel`. `start` returns the started task, an ordered event stream, and a terminal future. A task outside the declared scope returns `CAPABILITY_DENIED`; a name in the allowlist that is not configured returns `TASK_NOT_FOUND`. Four tasks may run at once. Stream buffers are bounded and apply backpressure to slow consumers. Dropping the event stream requests cancellation, and finished tasks remain queryable for 300 seconds.

## Visual decorations

Declare decoration groups in `plugin.toml`:

```toml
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

Highlights, virtual text, and signs reference a group by name. Themes override groups with `[plugin_decorations.<plugin>.<group>]`. Group IDs are local to the plugin and may not use the built-in style names.

## Documentation

The authoring guide covers scaffolding, building, installing, releasing, and troubleshooting:

https://github.com/uint82/kawi/blob/main/docs/help/plugin-authoring.md

The WIT contract is the source of truth for host methods, events, and error codes. Capability names and scopes are defined in the authoring guide and the plugin capability reference.

## License

GPL-3.0-or-later
