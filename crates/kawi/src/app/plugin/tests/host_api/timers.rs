use kawi_plugin::{Capability, Scope, TimerInfo, INVALID_PARAMS, MAX_PLUGIN_TIMERS};
use serde_json::{json, Value};

use super::{app, grant, request};
use crate::app::App;

fn timers(app: &mut App) -> Vec<TimerInfo> {
    let value = request(app, "timer.list", Value::Null).expect("list timers");
    serde_json::from_value(value).expect("timer list")
}

#[test]
fn timer_every_recovers_after_cancelling_at_the_plugin_limit() {
    let mut app = app();
    grant(&mut app, Capability::EditorSchedule, Scope::Unscoped);
    for _ in 0..MAX_PLUGIN_TIMERS {
        request(&mut app, "timer.after", json!({ "delay_ms": 0 })).expect("register after");
    }

    let error = request(&mut app, "timer.every", json!({ "interval_ms": 10 }))
        .expect_err("register at limit");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(timers(&mut app).len(), MAX_PLUGIN_TIMERS);

    let first = timers(&mut app)[0].id;
    let cancelled = request(&mut app, "timer.cancel", json!({ "timer": first })).expect("cancel");
    assert_eq!(cancelled, Value::Bool(true));
    let value = request(&mut app, "timer.every", json!({ "interval_ms": 10 }))
        .expect("register after cancel");
    let id = value.as_u64().expect("timer id");
    assert_eq!(id, MAX_PLUGIN_TIMERS as u64 + 1);

    let listed = timers(&mut app);
    assert_eq!(listed.len(), MAX_PLUGIN_TIMERS);
    assert!(listed
        .iter()
        .any(|timer| timer.id == id && timer.interval_ms == Some(10)));
}

#[test]
fn stopping_a_plugin_clears_only_its_timers() {
    let mut app = app();
    grant(&mut app, Capability::EditorSchedule, Scope::Unscoped);
    request(&mut app, "timer.after", json!({ "delay_ms": 60_000 })).expect("plugin timer");
    let other = app
        .handle_plugin_request("other", "timer.after", json!({ "delay_ms": 60_000 }))
        .expect("other timer")
        .as_u64()
        .expect("other timer id");

    app.plugins.stop_plugin("test");

    assert!(timers(&mut app).is_empty());
    let value = app
        .handle_plugin_request("other", "timer.list", Value::Null)
        .expect("list other timers");
    let others: Vec<TimerInfo> = serde_json::from_value(value).expect("other timers");
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].id, other);
}
