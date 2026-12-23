use crate::highlight::{Document, RuntimeCache};
use crate::limits::MAX_FILE_BYTES;
use crate::span::{SyntaxRequest, SyntaxResult};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

mod worker;

use worker::run;

pub struct SyntaxService {
    shared: Arc<Shared>,
    results: Receiver<SyntaxResult>,
    worker: Option<JoinHandle<()>>,
}

struct Shared {
    request: Mutex<Option<Queued>>,
    ready: Condvar,
    shutdown: AtomicBool,
    generation: AtomicU64,
    runtimes: RuntimeCache,
}

struct Queued {
    generation: u64,
    request: SyntaxRequest,
}

impl SyntaxService {
    pub fn new() -> Self {
        let (wake, _) = mpsc::channel();
        Self::with_wake(wake)
    }

    pub fn with_wake(wake: Sender<()>) -> Self {
        Self::create(wake, false)
    }

    pub fn with_windowed_wake(wake: Sender<()>) -> Self {
        Self::create(wake, true)
    }

    fn create(wake: Sender<()>, windowed: bool) -> Self {
        let (sender, results) = mpsc::channel();
        let shared = Arc::new(Shared {
            request: Mutex::new(None),
            ready: Condvar::new(),
            shutdown: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            runtimes: RuntimeCache::new(),
        });
        let worker = {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("kawi-syntax".to_string())
                .spawn(move || run(shared, sender, wake, windowed))
                .ok()
        };
        Self {
            shared,
            results,
            worker,
        }
    }

    pub fn submit(&self, request: SyntaxRequest) -> u64 {
        let generation = self
            .shared
            .generation
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        let mut slot = self
            .shared
            .request
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(queued) = slot.as_mut() {
            if can_merge(queued, &request) {
                merge_request(queued, generation, request);
                self.shared.ready.notify_one();
                return generation;
            }
        }
        *slot = Some(Queued {
            generation,
            request,
        });
        self.shared.ready.notify_one();
        generation
    }

    pub fn cancel(&self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        let mut slot = self
            .shared
            .request
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *slot = None;
    }

    /// Paints the visible window before the first frame, sharing compiled
    /// runtimes with the worker.
    pub fn highlight_now(&self, request: SyntaxRequest) -> SyntaxResult {
        let generation = self
            .shared
            .generation
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        let key = request.key;
        let (window, spans) = if request.text.len_bytes() > MAX_FILE_BYTES {
            (key.top..key.end, Vec::new())
        } else {
            match self.shared.runtimes.get(key.language) {
                Some(runtime) => {
                    let mut document =
                        Document::with_runtimes(key.language, self.shared.runtimes.clone());
                    document.first_paint(&request, &runtime)
                }
                None => (key.top..key.end, Vec::new()),
            }
        };
        SyntaxResult {
            key,
            generation,
            window,
            spans,
        }
    }

    pub fn try_recv(&self) -> Option<SyntaxResult> {
        self.results.try_recv().ok()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<SyntaxResult> {
        self.results.recv_timeout(timeout).ok()
    }

    pub fn detach(&mut self) {
        self.signal_shutdown();
        self.worker.take();
    }

    fn signal_shutdown(&self) {
        {
            let _slot = self
                .shared
                .request
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            self.shared.shutdown.store(true, Ordering::SeqCst);
        }
        self.shared.ready.notify_one();
    }
}

impl Default for SyntaxService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SyntaxService {
    fn drop(&mut self) {
        self.signal_shutdown();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn can_merge(queued: &Queued, request: &SyntaxRequest) -> bool {
    let current = &queued.request;
    current.key.document == request.key.document
        && current.key.language == request.key.language
        && !current.edits.is_empty()
        && current.key.revision == request.base_revision
        // Empty edits only describe the text when nothing changed; otherwise
        // the edit trail is incomplete (e.g. the buffer trimmed its history).
        && (!request.edits.is_empty() || request.key.revision == current.key.revision)
}

fn merge_request(queued: &mut Queued, generation: u64, request: SyntaxRequest) {
    let current = &mut queued.request;
    current.edits.extend(request.edits);
    current.key = request.key;
    current.text = request.text;
    queued.generation = generation;
}

fn next_request(shared: &Shared) -> Option<Queued> {
    let mut slot = shared
        .request
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    loop {
        if shared.shutdown.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(request) = slot.take() {
            return Some(request);
        }
        slot = shared
            .ready
            .wait(slot)
            .unwrap_or_else(|error| error.into_inner());
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
