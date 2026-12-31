use kawi_plugin::HostPaths;
use serde_json::{Map, Value};

type Variable = (&'static str, fn(&HostPaths) -> String);

const VARIABLES: &[Variable] = &[
    ("$WORKSPACE", |paths| paths.workspace.display().to_string()),
    ("$PLUGIN_DIR", |paths| {
        paths.plugin_dir.display().to_string()
    }),
    ("$CONFIG", |paths| paths.config.display().to_string()),
    ("$HOME", |paths| paths.home.display().to_string()),
    ("$PLUGIN_DATA", |paths| {
        paths.plugin_data.display().to_string()
    }),
];

pub fn resolve_value(value: &Value, paths: &HostPaths) -> Value {
    match value {
        Value::String(text) => Value::String(resolve_string(text, paths)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| resolve_value(item, paths))
                .collect(),
        ),
        Value::Object(object) => Value::Object(resolve_object(object, paths)),
        _ => value.clone(),
    }
}

pub fn resolve_object(object: &Map<String, Value>, paths: &HostPaths) -> Map<String, Value> {
    object
        .iter()
        .map(|(key, value)| (key.clone(), resolve_value(value, paths)))
        .collect()
}

pub fn resolve_string(text: &str, paths: &HostPaths) -> String {
    let mut resolved = text.to_string();
    for (token, value) in VARIABLES {
        if resolved.contains(token) {
            resolved = resolved.replace(token, &value(paths));
        }
    }
    resolved
}
