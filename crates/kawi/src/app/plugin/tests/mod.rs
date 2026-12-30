mod autocmds;
mod common;
mod composition;
mod core;
mod extensions;
mod frame_wait;
#[cfg(feature = "wasm")]
mod fuzzy_finder;
#[cfg(all(feature = "wasm", unix))]
mod git_gutter;
mod host_api;
#[cfg(feature = "wasm")]
mod host_gate;
mod keymaps;
mod manager;
#[cfg(feature = "wasm")]
mod manager_cleanup;
mod panel;
mod queue;
mod reload;
mod settings;
mod settings_ui;
#[cfg(feature = "wasm")]
mod surround;
mod visual;
mod wasm;
#[cfg(feature = "wasm")]
mod wasm_automation;
#[cfg(feature = "wasm")]
mod wasm_composition;
#[cfg(feature = "wasm")]
mod wasm_events;
#[cfg(feature = "wasm")]
mod wasm_extensions;
#[cfg(all(feature = "wasm", unix))]
mod wasm_jobs;
#[cfg(feature = "wasm")]
mod wasm_ordering;
#[cfg(all(feature = "wasm", unix))]
mod wasm_panels;
#[cfg(feature = "wasm")]
mod wasm_responsiveness;
#[cfg(all(feature = "wasm", unix))]
mod wasm_tasks;
