use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use kawi_plugin::TASK_NOT_FOUND;

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kawi_plugin_task_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn spec(script: &str) -> TaskSpec {
    TaskSpec {
        name: "sleep".to_string(),
        command: "sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        cwd: None,
        env: Default::default(),
        parser: kawi_task::ParserSpec::None,
    }
}

fn process_is_alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn wait_for_pid(path: &std::path::Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            let pid = text.trim();
            if !pid.is_empty() {
                return pid.to_string();
            }
        }
        assert!(Instant::now() < deadline, "task did not write its pid");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[cfg(unix)]
fn stopping_a_plugin_kills_its_running_tasks() {
    let dir = temp_dir("stop");
    let pid_file = dir.join("pid");
    let script = format!("echo $$ > '{}'; exec sleep 10", pid_file.display());
    let (wake, _) = mpsc::channel();
    let mut manager = PluginTaskManager::default();
    let started = manager.start("demo", &spec(&script), &dir, wake).unwrap();
    let pid = wait_for_pid(&pid_file);
    assert!(process_is_alive(&pid), "child {pid} was not running");

    manager.stop_plugin("demo");

    let error = manager.status("demo", started.job).unwrap_err();
    assert_eq!(error.code, TASK_NOT_FOUND);
    assert!(!process_is_alive(&pid), "child {pid} survived plugin stop");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(unix)]
fn stopping_one_plugin_leaves_another_plugins_task_running() {
    let dir = temp_dir("stop-isolation");
    let (wake, _) = mpsc::channel();
    let mut manager = PluginTaskManager::default();
    let owned = manager
        .start("owner", &spec("exec sleep 10"), &dir, wake.clone())
        .unwrap();
    let other = manager
        .start("other", &spec("exec sleep 10"), &dir, wake)
        .unwrap();

    manager.stop_plugin("owner");

    assert_eq!(
        manager.status("owner", owned.job).unwrap_err().code,
        TASK_NOT_FOUND
    );
    assert_eq!(
        manager.status("other", other.job).unwrap().state,
        kawi_plugin::TaskState::Running
    );
    manager.shutdown();
    fs::remove_dir_all(dir).unwrap();
}
