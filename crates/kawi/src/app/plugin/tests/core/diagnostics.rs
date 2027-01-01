use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kawi_buffer::Buffer;
use serde_json::Value;

use super::{clear_diagnostics, diagnostics_params, publish_diagnostic};
use crate::app::plugin::tests::common::{temp_dir, write_manifest};
use crate::app::problems::Problem;
use crate::app::App;
use crate::keymap::Flavor;

const PLUGIN: &str = "lint";
const DIAGNOSTIC_PUBLISH_LIMIT: usize = 20;
const EXPIRED_RATE_WINDOW: Duration = Duration::from_secs(2);

fn open_named_app(name: &str) -> (PathBuf, PathBuf, App) {
    let dir = temp_dir(name);
    let path = dir.join("alpha.txt");
    fs::write(&path, "alpha\n").unwrap();
    let app = App::new(
        Buffer::from_file(path.to_str().unwrap()).unwrap(),
        Flavor::Vim,
    );
    (dir, path, app)
}

fn collect_problems(app: &App, path: &Path) -> Vec<Problem> {
    app.problems
        .problems_for_path(path)
        .into_iter()
        .cloned()
        .collect()
}

#[test]
fn denied_editor_set_diagnostics_through_the_host_gate_leaves_diagnostics_unchanged() {
    let root = temp_dir("diagnostics-host-gate");
    write_manifest(&root, PLUGIN, "0.1.0", "");
    let (dir, path, mut app) = open_named_app("diagnostics-host-gate-buffer");
    app.plugins.catalog = kawi_plugin::load_catalog(&root);
    publish_diagnostic(&mut app, PLUGIN, 0, 0, 0, 1);
    let before = collect_problems(&app, &path);
    let logs = app.plugins.logs(PLUGIN);
    let params = diagnostics_params(&app, Vec::<Value>::new());

    let redraw =
        app.handle_plugin_host_request(PLUGIN, Value::Null, "editor.set_diagnostics", params);

    assert!(!redraw);
    let mut expected_logs = logs;
    expected_logs.extend([
        "denied diagnostics.publish".to_string(),
        "diagnostics.publish is not declared by the plugin manifest; declare it under [capabilities] in plugin.toml or remove the call".to_string(),
    ]);
    assert_eq!(app.plugins.logs(PLUGIN), expected_logs);
    assert_eq!(collect_problems(&app, &path), before);
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn diagnostics_publish_recovers_after_the_rate_limit_window() {
    let (dir, path, mut app) = open_named_app("diagnostics-rate-recovery");
    for _ in 0..DIAGNOSTIC_PUBLISH_LIMIT {
        assert!(clear_diagnostics(&mut app, PLUGIN));
    }
    assert!(!clear_diagnostics(&mut app, PLUGIN));
    assert!(app.problems.problems_for_path(&path).is_empty());

    app.plugins
        .diagnostic_windows
        .get_mut(PLUGIN)
        .expect("diagnostic window")
        .started = Instant::now() - EXPIRED_RATE_WINDOW;
    publish_diagnostic(&mut app, PLUGIN, 0, 0, 0, 1);

    assert_eq!(app.problems.problems_for_path(&path).len(), 1);
    fs::remove_dir_all(dir).unwrap();
}
