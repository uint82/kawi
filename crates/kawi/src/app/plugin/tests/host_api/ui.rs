use std::collections::BTreeMap;
use std::path::Path;

use kawi_plugin::{load_catalog, Capability, EffectiveCapabilities, Scope};
use serde_json::Value;

use super::{app, PLUGIN};
use crate::app::plugin::tests::common::write_manifest;
use crate::app::App;

mod message;
mod overlay;
mod panel;
mod progress;
mod statusline;

fn catalog_app(root: &Path, capabilities: &[Capability]) -> App {
    let requested = capabilities
        .iter()
        .map(|capability| format!("\"{}\" = true\n", capability.name()))
        .collect::<String>();
    write_manifest(
        root,
        PLUGIN,
        "0.1.0",
        &format!("\n[capabilities]\n{requested}"),
    );
    let mut app = app();
    app.plugins.catalog = load_catalog(root);
    let granted = capabilities
        .iter()
        .map(|capability| (*capability, Scope::Unscoped))
        .collect::<BTreeMap<_, _>>();
    app.plugins.capabilities.replace(BTreeMap::from([(
        PLUGIN.to_string(),
        EffectiveCapabilities { granted },
    )]));
    app
}

fn revoke(app: &mut App, capability: Capability) -> BTreeMap<String, EffectiveCapabilities> {
    let saved = app.plugins.capabilities.snapshot();
    let mut grants = saved.clone();
    grants
        .get_mut(PLUGIN)
        .expect("plugin grants")
        .granted
        .remove(&capability);
    app.plugins.capabilities.replace(grants);
    saved
}

fn restore(app: &mut App, grants: BTreeMap<String, EffectiveCapabilities>) {
    app.plugins.capabilities.replace(grants);
}

fn outer_request(app: &mut App, method: &str, params: Value) -> bool {
    app.handle_plugin_host_request(PLUGIN, Value::Null, method, params)
}

fn assert_only_denial_logged(app: &App, before: &[String], capability: &str) {
    let mut expected = before.to_vec();
    expected.extend([
        format!("denied {capability}"),
        format!("{capability} is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call"),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected);
}
