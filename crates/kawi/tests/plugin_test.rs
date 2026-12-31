#![cfg(feature = "wasm")]

#[path = "plugin_test/support.rs"]
mod support;

#[path = "plugin_test/callbacks.rs"]
mod callbacks;

#[path = "plugin_test/environment.rs"]
mod environment;

#[path = "plugin_test/faults.rs"]
mod faults;

#[path = "plugin_test/events.rs"]
mod events;

#[path = "plugin_test/fuzzy.rs"]
mod fuzzy;

#[path = "plugin_test/holds.rs"]
mod holds;

#[path = "plugin_test/invocation.rs"]
mod invocation;

#[path = "plugin_test/jobs.rs"]
mod jobs;

#[path = "plugin_test/reporting.rs"]
mod reporting;

#[path = "plugin_test/requests.rs"]
mod requests;
