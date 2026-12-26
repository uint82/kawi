use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use bytes::Bytes;
use tokio::io::AsyncWrite;
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::p2::{OutputStream, Pollable, StreamResult};

pub(super) const OUTPUT_LIMIT: usize = 64 * 1024;
const WRITE_PERMIT: usize = 4096;

#[derive(Debug, Default)]
struct Buffered {
    bytes: Vec<u8>,
    truncated: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct OutputSink {
    limit: usize,
    buffered: Arc<Mutex<Buffered>>,
}

pub(super) struct DrainedOutput {
    pub(super) text: String,
    pub(super) truncated: bool,
}

impl OutputSink {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            limit,
            buffered: Arc::new(Mutex::new(Buffered::default())),
        }
    }

    pub(super) fn take(&self) -> DrainedOutput {
        let mut buffered = self.buffered.lock().unwrap();
        let bytes = std::mem::take(&mut buffered.bytes);
        let truncated = std::mem::replace(&mut buffered.truncated, false);
        DrainedOutput {
            text: String::from_utf8_lossy(&bytes).into_owned(),
            truncated,
        }
    }

    fn append(&self, bytes: &[u8]) {
        let mut buffered = self.buffered.lock().unwrap();
        let room = self.limit.saturating_sub(buffered.bytes.len());
        let keep = bytes.len().min(room);
        buffered.bytes.extend_from_slice(&bytes[..keep]);
        if keep < bytes.len() {
            buffered.truncated = true;
        }
    }
}

pub(super) fn output_sinks() -> (OutputSink, OutputSink) {
    (OutputSink::new(OUTPUT_LIMIT), OutputSink::new(OUTPUT_LIMIT))
}

#[wasmtime_wasi::async_trait]
impl OutputStream for OutputSink {
    fn write(&mut self, bytes: Bytes) -> StreamResult<()> {
        self.append(&bytes);
        Ok(())
    }

    fn flush(&mut self) -> StreamResult<()> {
        Ok(())
    }

    fn check_write(&mut self) -> StreamResult<usize> {
        Ok(WRITE_PERMIT)
    }
}

#[wasmtime_wasi::async_trait]
impl Pollable for OutputSink {
    async fn ready(&mut self) {}
}

impl AsyncWrite for OutputSink {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.append(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl IsTerminal for OutputSink {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for OutputSink {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(self.clone())
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discards_writes_beyond_the_limit_without_blocking_the_guest() {
        let mut sink = OutputSink::new(8);
        assert_eq!(sink.check_write().unwrap(), WRITE_PERMIT);
        sink.write(Bytes::from_static(b"123456")).unwrap();
        sink.write(Bytes::from_static(b"7890")).unwrap();
        assert_eq!(sink.check_write().unwrap(), WRITE_PERMIT);
        let drained = sink.take();
        assert_eq!(drained.text, "12345678");
        assert!(drained.truncated);
    }

    #[test]
    fn drains_clear_the_buffer_for_later_writes() {
        let sink = OutputSink::new(8);
        let mut stream = sink.clone();
        stream.write(Bytes::from_static(b"first")).unwrap();
        assert_eq!(sink.take().text, "first");
        assert_eq!(sink.take().text, "");
        stream.write(Bytes::from_static(b"second")).unwrap();
        let drained = sink.take();
        assert_eq!(drained.text, "second");
        assert!(!drained.truncated);
    }

    #[test]
    fn clones_share_one_bounded_buffer() {
        let (sink, other) = output_sinks();
        let mut first = sink.clone();
        let mut second = other.clone();
        first.write(Bytes::from_static(b"one ")).unwrap();
        second.write(Bytes::from_static(b"two")).unwrap();
        assert_eq!(sink.take().text, "one ");
        assert_eq!(other.take().text, "two");
    }
}
