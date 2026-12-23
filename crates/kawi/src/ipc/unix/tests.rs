use super::*;
use std::sync::mpsc::channel;
use std::time::Instant;

fn temp_root(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "kawi_ipc_{}_{}_{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos(),
        name
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn fallback_socket_paths_fit_the_platform_limit() {
    let name = instance_name(Path::new("/tmp/kawi-socket-length"));
    let path = fallback_directory().join(name);
    assert!(
        path.as_os_str().as_encoded_bytes().len() <= SOCKET_PATH_LIMIT,
        "{}",
        path.display()
    );
}

#[test]
fn read_request_clears_inherited_nonblocking_mode() {
    use std::os::fd::AsRawFd;

    let (mut client, mut server) = UnixStream::pair().unwrap();
    server.set_nonblocking(true).unwrap();
    client.write_all(b"OPEN_WAIT 4\n/tmp").unwrap();
    assert_eq!(read_request(&mut server).unwrap(), PathBuf::from("/tmp"));
    let flags = unsafe { libc::fcntl(server.as_raw_fd(), libc::F_GETFL) };
    assert!(flags >= 0);
    assert_eq!(flags & libc::O_NONBLOCK, 0);
}

#[test]
fn server_and_client_handshake() {
    let root = temp_root("handshake");
    let file = root.join("COMMIT_EDITMSG");
    fs::write(&file, "message\n").unwrap();
    let (wake, _wake_rx) = channel();
    let server = Server::start(&root, wake).unwrap();
    let socket = server.path().to_path_buf();
    let client_file = file.clone();
    let client = thread::spawn(move || wait_on(&socket, &client_file));
    let deadline = Instant::now() + Duration::from_secs(2);
    let event = loop {
        if let Some(event) = server.try_recv() {
            break event;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    match event {
        Event::OpenWait { path, connection } => {
            assert_eq!(path, file);
            connection.reply(WaitOutcome::Saved).unwrap();
        }
    }
    assert_eq!(client.join().unwrap().unwrap(), WaitOutcome::Saved);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn instances_have_distinct_sockets_and_private_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_root("instances");
    let (wake, _wake_rx) = channel();
    let first = Server::start(&root, wake.clone()).unwrap();
    let second = Server::start(&root, wake).unwrap();
    assert_ne!(first.path(), second.path());
    let mode = fs::metadata(first.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let parent = first.path().parent().unwrap();
    let mode = fs::metadata(parent).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn detach_removes_the_socket() {
    let root = temp_root("detach");
    let (wake, _wake_rx) = channel();
    let mut server = Server::start(&root, wake).unwrap();
    let path = server.path().to_path_buf();
    assert!(path.exists());
    server.detach();
    assert!(!path.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn stale_socket_fails_fast() {
    let root = temp_root("stale");
    let path = root.join("stale.sock");
    let listener = UnixListener::bind(&path).unwrap();
    drop(listener);
    let error = wait_on(&path, &root.join("message")).unwrap_err();
    assert!(error.to_string().contains("connect"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn missing_socket_fails_fast() {
    let root = temp_root("missing");
    let error = wait_on(&root.join("missing.sock"), &root.join("message")).unwrap_err();
    assert!(error.to_string().contains("connect"));
    let _ = fs::remove_dir_all(root);
}
