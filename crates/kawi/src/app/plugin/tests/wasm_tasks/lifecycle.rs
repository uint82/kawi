use std::fs;

use kawi_plugin::{RpcError, TaskStartResult, TaskState, TaskStatusResult, TASK_NOT_FOUND};
use serde_json::json;

use super::{setup, PLUGIN};
use crate::app::App;

fn start_sleep_task(app: &mut App) -> TaskStartResult {
    let value = app
        .handle_plugin_request(PLUGIN, "task.start", json!({ "name": "sleep" }))
        .expect("start task");
    serde_json::from_value(value).expect("start result")
}

fn task_status(app: &mut App, job: u64) -> Result<TaskStatusResult, RpcError> {
    let value = app.handle_plugin_request(PLUGIN, "task.status", json!({ "job": job }))?;
    Ok(serde_json::from_value(value).expect("task status"))
}

#[test]
fn reloading_a_plugin_stops_its_task() {
    let (mut app, root) = setup();
    let started = start_sleep_task(&mut app);
    assert_eq!(
        task_status(&mut app, started.job).unwrap().state,
        TaskState::Running
    );

    app.plugins
        .reload(
            &mut app.commands,
            &mut app.keymaps,
            &app.leaders,
            Some(PLUGIN),
        )
        .unwrap();

    assert_eq!(
        task_status(&mut app, started.job).unwrap_err().code,
        TASK_NOT_FOUND
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reloading_all_plugins_stops_every_task() {
    let (mut app, root) = setup();
    let first = start_sleep_task(&mut app);
    let second = start_sleep_task(&mut app);

    app.plugins
        .reload(&mut app.commands, &mut app.keymaps, &app.leaders, None)
        .unwrap();

    for job in [first.job, second.job] {
        assert_eq!(task_status(&mut app, job).unwrap_err().code, TASK_NOT_FOUND);
    }
    fs::remove_dir_all(root).unwrap();
}
