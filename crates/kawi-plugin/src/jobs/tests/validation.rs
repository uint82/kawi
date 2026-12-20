use super::*;
use crate::protocol::{
    CAPABILITY_DENIED, INVALID_PARAMS, MAX_JOB_ARGUMENT_BYTES, MAX_JOB_ARGUMENT_TOTAL_BYTES,
};

#[test]
fn rejects_a_command_outside_the_scope() {
    let (manager, _receiver) = manager("scoped", &["/bin/sh"]);
    let error = manager
        .open(&plugin("scoped"), params("true", &[]))
        .unwrap_err();
    assert_eq!(error.code, CAPABILITY_DENIED);
}

#[test]
fn rejects_a_cwd_outside_the_workspace() {
    let (manager, _receiver) = manager("cwd", &["/bin/sh"]);
    let mut params = params("/bin/sh", &[]);
    params.cwd = Some("/".to_string());
    let error = manager.open(&plugin("cwd"), params).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
}

#[test]
fn rejects_oversized_argument_total() {
    let (manager, _receiver) = manager("args", &["/bin/sh"]);
    let mut params = params("/bin/sh", &[]);
    let count = MAX_JOB_ARGUMENT_TOTAL_BYTES / MAX_JOB_ARGUMENT_BYTES + 1;
    params.args = vec!["x".repeat(MAX_JOB_ARGUMENT_BYTES); count];
    let error = manager.open(&plugin("args"), params).unwrap_err();
    assert_eq!(error.code, INVALID_PARAMS);
}

#[test]
fn rejects_invalid_environment() {
    let (manager, _receiver) = manager("env", &["/bin/sh"]);
    for (key, value) in [
        ("", "value"),
        ("INVALID=KEY", "value"),
        ("KEY\0", "value"),
        ("KEY", "value\0"),
    ] {
        let mut params = params("/bin/sh", &[]);
        params.env.insert(key.to_string(), value.to_string());
        let error = manager.open(&plugin("env"), params).unwrap_err();
        assert_eq!(error.code, INVALID_PARAMS, "{key}");
    }
}

#[test]
fn forwards_environment() {
    let (manager, receiver) = manager("env-pass", &["/bin/sh"]);
    let mut params = params("/bin/sh", &["-c", "printf \"$KAWI_JOB_TEST\""]);
    params
        .env
        .insert("KAWI_JOB_TEST".to_string(), "forwarded".to_string());
    let job = manager.open(&plugin("env-pass"), params).expect("open").job;
    assert_eq!(output_text(&receiver, job), "forwarded");
    wait_exit(&receiver, job);
}

#[cfg(unix)]
fn data_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("kawi-job-data-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn creates_plugin_data_for_a_cwd_inside_it() {
    let root = data_root("inside");
    let data = root.join("data");
    let environment = HostEnvironment::default().with_plugin_data(Some(data.clone()));
    let mut request = params("/bin/sh", &[]);
    request.cwd = Some("$PLUGIN_DATA".to_string());
    let plugin = plugin("cwd-data");

    let path = super::super::validate::validate(&plugin, &environment, &request).unwrap();

    assert!(data.is_dir());
    assert_eq!(path, std::fs::canonicalize(&data).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_a_cwd_that_leaves_plugin_data_with_parent_components() {
    let root = data_root("parent");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let environment = HostEnvironment::default().with_plugin_data(Some(data));
    let mut request = params("/bin/sh", &[]);
    request.cwd = Some("$PLUGIN_DATA/..".to_string());
    let plugin = plugin("cwd-parent");

    let error = super::super::validate::validate(&plugin, &environment, &request).unwrap_err();

    assert_eq!(error.code, INVALID_PARAMS);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn rejects_a_cwd_through_a_symlink_that_leaves_plugin_data() {
    use std::os::unix::fs::symlink;

    let root = data_root("symlink");
    let data = root.join("data");
    let outside = root.join("outside");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    symlink(&outside, data.join("link")).unwrap();
    let environment = HostEnvironment::default().with_plugin_data(Some(data));
    let mut request = params("/bin/sh", &[]);
    request.cwd = Some("$PLUGIN_DATA/link".to_string());
    let plugin = plugin("cwd-symlink");

    let error = super::super::validate::validate(&plugin, &environment, &request).unwrap_err();

    assert_eq!(error.code, INVALID_PARAMS);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn manager_resolves_a_cwd_inside_plugin_data() {
    let root = data_root("manager");
    let data = root.join("data");
    let (manager, _receiver) = manager("cwd-manager", &["/bin/sh"]);
    let mut plugin = plugin("cwd-manager");
    plugin.data_dir = Some(data.clone());
    let mut request = params("/bin/sh", &["-c", "exit 0"]);
    request.cwd = Some("$PLUGIN_DATA".to_string());

    let job = manager.open(&plugin, request).expect("open").job;

    assert!(data.is_dir());
    assert!(job > 0);
    std::fs::remove_dir_all(root).unwrap();
}
