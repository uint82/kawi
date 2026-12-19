mod executable;
#[cfg(target_os = "linux")]
mod landlock;
mod sandbox;
mod slots;

pub use executable::{executable_interpreter, find_executable, find_executable_in};
pub use sandbox::{configure_sandbox, sandbox_abi, sandbox_status, SandboxPolicy, SandboxStatus};
pub use slots::{ProcessPool, ProcessSlot};

use std::io;
use std::process::{Child, Command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSignal {
    Hangup,
    Interrupt,
    Terminate,
    Kill,
}

pub fn configure(command: &mut Command) {
    #[cfg(unix)]
    configure_unix(command);
}

pub fn configure_session(command: &mut Command) {
    #[cfg(unix)]
    configure_session_unix(command);
}

pub fn signal_group(pid: u32, signal: ProcessSignal) {
    #[cfg(unix)]
    signal_unix(pid, signal);
    #[cfg(not(unix))]
    let _ = (pid, signal);
}

pub fn terminate(child: &mut Child) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    signal_group(child.id(), ProcessSignal::Kill);
    let _ = child.kill();
    let _ = child.wait();
}

pub fn terminate_detached(child: &mut Child) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    signal_group(child.id(), ProcessSignal::Kill);
    let _ = child.kill();
}

#[cfg(unix)]
fn configure_unix(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        command.pre_exec(|| {
            if libc::setpgid(0, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            #[cfg(target_os = "linux")]
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(unix)]
fn configure_session_unix(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            #[cfg(target_os = "linux")]
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(unix)]
fn signal_unix(pid: u32, signal: ProcessSignal) {
    let Ok(pid) = i32::try_from(pid) else {
        return;
    };
    let signal = match signal {
        ProcessSignal::Hangup => libc::SIGHUP,
        ProcessSignal::Interrupt => libc::SIGINT,
        ProcessSignal::Terminate => libc::SIGTERM,
        ProcessSignal::Kill => libc::SIGKILL,
    };
    unsafe {
        libc::kill(-pid, signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[test]
    #[cfg(unix)]
    fn terminate_stops_the_process_group() {
        let mut command = Command::new("cat");
        command.stdout(Stdio::null()).stderr(Stdio::null());
        configure(&mut command);
        let mut child = command.spawn().expect("spawn");
        let pid = child.id();
        terminate(&mut child);
        assert!(child.try_wait().expect("wait").is_some());
        assert_ne!(unsafe { libc::kill(pid as i32, 0) }, 0);
    }

    #[test]
    #[cfg(unix)]
    fn terminate_detached_stops_the_process_group() {
        let mut command = Command::new("cat");
        command.stdout(Stdio::null()).stderr(Stdio::null());
        configure(&mut command);
        let mut child = command.spawn().expect("spawn");
        let pid = child.id();
        terminate_detached(&mut child);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while child.try_wait().expect("wait").is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "process was not killed"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_ne!(unsafe { libc::kill(pid as i32, 0) }, 0);
    }
}
