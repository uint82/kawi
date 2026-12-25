use std::io::{self, Read};
use std::os::fd::{AsFd, BorrowedFd};
use std::process::{ChildStderr, ChildStdout};

use super::MAX_OUTPUT_BYTES;

const READ_BUFFER_BYTES: usize = 8192;
const READS_PER_TURN: usize = MAX_OUTPUT_BYTES / READ_BUFFER_BYTES;

pub(super) struct OutputCapture {
    stdout: OutputPipe<ChildStdout>,
    stderr: OutputPipe<ChildStderr>,
}

impl OutputCapture {
    pub(super) fn new(
        stdout: Option<ChildStdout>,
        stderr: Option<ChildStderr>,
    ) -> io::Result<Self> {
        Ok(Self {
            stdout: OutputPipe::new(stdout)?,
            stderr: OutputPipe::new(stderr)?,
        })
    }

    pub(super) fn fds(&self) -> [Option<BorrowedFd<'_>>; 2] {
        [self.stdout.fd(), self.stderr.fd()]
    }

    pub(super) fn read_ready(&mut self, ready: [bool; 2]) {
        if ready[0] {
            self.stdout.read_turn();
        }
        if ready[1] {
            self.stderr.read_turn();
        }
    }

    pub(super) fn drain(&mut self) {
        self.stdout.drain();
        self.stderr.drain();
    }

    pub(super) fn into_strings(self) -> (String, String) {
        (self.stdout.into_string(), self.stderr.into_string())
    }
}

struct OutputPipe<T> {
    stream: Option<T>,
    bytes: Vec<u8>,
}

enum ReadState {
    Progress,
    WouldBlock,
    Closed,
}

impl<T: Read + AsFd> OutputPipe<T> {
    fn new(stream: Option<T>) -> io::Result<Self> {
        if let Some(stream) = stream.as_ref() {
            kawi_process::set_pipe_nonblocking(stream)?;
        }
        Ok(Self {
            stream,
            bytes: Vec::new(),
        })
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.stream.as_ref().map(AsFd::as_fd)
    }

    fn read_turn(&mut self) {
        for _ in 0..READS_PER_TURN {
            if !matches!(self.read_once(), ReadState::Progress) {
                break;
            }
        }
    }

    fn read_once(&mut self) -> ReadState {
        let Some(stream) = self.stream.as_mut() else {
            return ReadState::Closed;
        };
        let mut buffer = [0_u8; READ_BUFFER_BYTES];
        match stream.read(&mut buffer) {
            Ok(0) => {
                self.stream = None;
                ReadState::Closed
            }
            Ok(read) => {
                let remaining = MAX_OUTPUT_BYTES.saturating_sub(self.bytes.len());
                self.bytes.extend_from_slice(&buffer[..read.min(remaining)]);
                ReadState::Progress
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => ReadState::WouldBlock,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => ReadState::WouldBlock,
            Err(_) => {
                self.stream = None;
                ReadState::Closed
            }
        }
    }

    fn drain(&mut self) {
        while self.bytes.len() < MAX_OUTPUT_BYTES && matches!(self.read_once(), ReadState::Progress)
        {
        }
    }
}

impl<T> OutputPipe<T> {
    fn into_string(self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}
