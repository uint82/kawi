use super::*;
use crate::memory::PluginMemory;
use crate::protocol::{JobState, ProcessJobParams};

fn open_background(manager: &JobManager, plugin: &str, command: &str, args: &[&str]) -> u64 {
    manager
        .open_background(
            &self::plugin(plugin),
            params(command, args),
            PluginMemory::new(),
        )
        .expect("open background job")
        .job
}

fn wait_ready(receiver: &mpsc::Receiver<PluginHostEvent>, job: u64) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let event = receiver
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("job ready");
        if matches!(event, PluginHostEvent::JobReady { job: ready, .. } if ready == job) {
            return;
        }
    }
}

#[test]
fn background_job_coalesces_notifications_until_drained() {
    let (manager, receiver) = manager("background", &["/bin/sh"]);
    let job = open_background(
        &manager,
        "background",
        "/bin/sh",
        &["-c", "printf out; printf err >&2; exit 4"],
    );
    wait_ready(&receiver, job);
    assert!(!matches!(
        receiver.try_recv(),
        Ok(PluginHostEvent::JobReady { .. })
    ));
    let mut output = Vec::new();
    let mut status = None;
    let deadline = Instant::now() + Duration::from_secs(5);
    while status.is_none() {
        let events = manager
            .poll("background", ProcessJobParams { job })
            .expect("poll");
        for event in events {
            match event {
                ProcessJobEvent::Output(event) => output.push(format!(
                    "{}:{}",
                    match event.stream {
                        crate::protocol::JobStream::Stdout => "out",
                        crate::protocol::JobStream::Stderr => "err",
                    },
                    event.data
                )),
                ProcessJobEvent::Exited(event) => status = Some(event.state),
            }
        }
        if status.is_none() {
            wait_ready(&receiver, job);
        }
        assert!(Instant::now() < deadline, "background job did not exit");
    }
    output.sort();
    assert_eq!(output, vec!["err:err", "out:out"]);
    assert_eq!(status, Some(JobState::Exited));
}

#[test]
fn killing_a_background_job_delivers_its_exit_notification() {
    let (manager, receiver) = manager("background-kill", &["/bin/sleep"]);
    let job = open_background(&manager, "background-kill", "/bin/sleep", &["5"]);
    manager
        .kill("background-kill", ProcessJobParams { job })
        .expect("kill");
    wait_ready(&receiver, job);
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        let events = manager
            .poll("background-kill", ProcessJobParams { job })
            .expect("poll");
        if let Some(ProcessJobEvent::Exited(event)) = events
            .into_iter()
            .find(|event| matches!(event, ProcessJobEvent::Exited(_)))
        {
            break event.state;
        }
        assert!(Instant::now() < deadline, "background job did not exit");
        wait_ready(&receiver, job);
    };
    assert_eq!(status, JobState::Killed);
}
