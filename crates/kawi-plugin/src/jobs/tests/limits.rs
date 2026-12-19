use super::*;
use crate::protocol::{ProcessJobParams, JOB_LIMIT, MAX_JOBS_PER_PLUGIN};
use kawi_process::ProcessPool;

fn manager_with_pool(
    name: &str,
    commands: &[&str],
    pool: ProcessPool,
) -> (JobManager, mpsc::Receiver<PluginHostEvent>) {
    let (events, receiver) = mpsc::channel();
    let (wake, _) = mpsc::channel();
    (
        JobManager::with_pool(
            registry(name, commands),
            HostEnvironment::default(),
            events,
            wake,
            pool,
        ),
        receiver,
    )
}

#[test]
fn enforces_the_running_job_limit() {
    let (manager, _receiver) = manager("limited", &["/bin/sleep"]);
    let mut jobs = Vec::new();
    for _ in 0..MAX_JOBS_PER_PLUGIN {
        jobs.push(open(&manager, "limited", "/bin/sleep", &["30"]));
    }
    let error = manager
        .open(&plugin("limited"), params("/bin/sleep", &["30"]))
        .unwrap_err();
    assert_eq!(error.code, JOB_LIMIT);
    manager.shutdown();
}

#[test]
fn terminating_a_job_releases_its_pool_slot() {
    let (manager, receiver) = manager_with_pool("limited", &["/bin/sleep"], ProcessPool::new(1));
    let job = open(&manager, "limited", "/bin/sleep", &["30"]);
    assert_eq!(
        manager
            .open(&plugin("limited"), params("/bin/sleep", &["30"]))
            .unwrap_err()
            .code,
        JOB_LIMIT
    );
    manager.kill("limited", ProcessJobParams { job }).unwrap();
    wait_exit(&receiver, job);
    open(&manager, "limited", "/bin/sleep", &["30"]);
    manager.shutdown();
}

#[test]
fn exiting_a_job_releases_its_pool_slot() {
    let (manager, receiver) = manager_with_pool("limited", &["/bin/sh"], ProcessPool::new(1));
    let job = open_with(&manager, &plugin("limited"), "/bin/sh", &["-c", "exit 0"]);
    wait_exit(&receiver, job);
    open_with(&manager, &plugin("limited"), "/bin/sh", &["-c", "exit 0"]);
    manager.shutdown();
}
