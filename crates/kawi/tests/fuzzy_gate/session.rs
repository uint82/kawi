use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, ExitStatus, MasterPty, PtySize};

use crate::screen::{Frame, ScreenReader, TERMINAL_COLS, TERMINAL_ROWS};

const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(10);

pub struct Session {
    child: Option<Box<dyn Child + Send + Sync>>,
    _master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    receiver: Receiver<Frame>,
    reader: Option<JoinHandle<()>>,
    last: Option<Frame>,
}

impl Session {
    pub fn spawn(command: CommandBuilder) -> Result<Self> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: TERMINAL_ROWS,
                cols: TERMINAL_COLS,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to open pty")?;
        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone pty reader")?;
        let child = pair
            .slave
            .spawn_command(command)
            .context("failed to spawn kawi")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take pty writer")?;
        drop(pair.slave);
        let master = pair.master;
        let (sender, receiver) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("fuzzy-gate-reader".to_string())
            .spawn(move || read_frames(&mut reader, &sender))
            .context("failed to start pty reader")?;
        Ok(Self {
            child: Some(child),
            _master: master,
            writer,
            receiver,
            reader: Some(handle),
            last: None,
        })
    }

    pub fn process_id(&self) -> Option<u32> {
        self.child.as_ref().and_then(|child| child.process_id())
    }

    pub fn send(&mut self, input: &[u8]) -> Result<Instant> {
        let at = Instant::now();
        self.writer
            .write_all(input)
            .with_context(|| format!("failed to send {:?}", String::from_utf8_lossy(input)))?;
        self.writer.flush().context("failed to flush pty input")?;
        Ok(at)
    }

    pub fn wait_until<F>(
        &mut self,
        timeout: Duration,
        what: &str,
        mut predicate: F,
    ) -> Result<Frame>
    where
        F: FnMut(&Frame) -> bool,
    {
        let deadline = Instant::now() + timeout;
        loop {
            let frame = self.receive(deadline, timeout, what)?;
            if predicate(&frame) {
                return Ok(frame);
            }
        }
    }

    pub fn settle(&mut self, quiet: Duration) -> Result<()> {
        loop {
            match self.receiver.recv_timeout(quiet) {
                Ok(frame) => self.last = Some(frame),
                Err(RecvTimeoutError::Timeout) => return Ok(()),
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("terminal closed while settling\n{}", self.last_screen())
                }
            }
        }
    }

    pub fn receive_until(&mut self, deadline: Instant) -> Result<Option<Frame>> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        match self.receiver.recv_timeout(remaining) {
            Ok(frame) => {
                self.last = Some(frame.clone());
                Ok(Some(frame))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                bail!(
                    "terminal closed while observing frames\n{}",
                    self.last_screen()
                )
            }
        }
    }

    pub fn last(&self) -> Result<&Frame> {
        self.last.as_ref().context("no terminal frame received")
    }

    pub fn wait_for_exit(&mut self, timeout: Duration) -> Result<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            let Some(child) = self.child.as_mut() else {
                bail!("kawi exit status was already collected");
            };
            if let Some(status) = child.try_wait().context("failed to poll kawi")? {
                self.child = None;
                self.join_reader();
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                self.child = None;
                bail!(
                    "kawi did not exit within {timeout:?}\n{}",
                    self.last_screen()
                );
            }
            thread::sleep(EXIT_POLL_INTERVAL);
        }
    }

    fn receive(&mut self, deadline: Instant, timeout: Duration, what: &str) -> Result<Frame> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            bail!(
                "timed out after {timeout:?} waiting for {what}\n{}",
                self.last_screen()
            );
        }
        match self.receiver.recv_timeout(remaining) {
            Ok(frame) => {
                self.last = Some(frame.clone());
                Ok(frame)
            }
            Err(RecvTimeoutError::Timeout) => {
                bail!(
                    "timed out after {timeout:?} waiting for {what}\n{}",
                    self.last_screen()
                )
            }
            Err(RecvTimeoutError::Disconnected) => {
                bail!(
                    "terminal closed while waiting for {what}\n{}",
                    self.last_screen()
                )
            }
        }
    }

    fn last_screen(&self) -> String {
        self.last
            .as_ref()
            .map_or_else(|| "<no frame>".to_string(), |frame| frame.screen_text())
    }

    fn join_reader(&mut self) {
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.join_reader();
    }
}

fn read_frames(reader: &mut dyn Read, sender: &mpsc::Sender<Frame>) {
    let mut screen = ScreenReader::new(TERMINAL_ROWS, TERMINAL_COLS);
    let mut buffer = [0u8; 65_536];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => {
                let at = Instant::now();
                for frame in screen.feed(&buffer[..count], at) {
                    if sender.send(frame).is_err() {
                        return;
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}
