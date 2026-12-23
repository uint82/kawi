use std::ops::Range;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use crate::highlight::{Document, RuntimeCache};
use crate::language::LanguageId;
use crate::limits::MAX_FILE_BYTES;
use crate::span::{SyntaxKey, SyntaxRequest, SyntaxResult, SyntaxSpan};

use super::{next_request, Queued, Shared};

struct Worker {
    runtimes: RuntimeCache,
    document: Option<Document>,
    document_id: Option<u64>,
    language: Option<LanguageId>,
    windowed: bool,
}

pub(super) fn run(
    shared: Arc<Shared>,
    sender: Sender<SyntaxResult>,
    wake: Sender<()>,
    windowed: bool,
) {
    let mut worker = Worker::new(shared.runtimes.clone(), windowed);
    while let Some(queued) = next_request(&shared) {
        let generation = queued.generation;
        let is_cancelled = || shared.generation.load(Ordering::SeqCst) != generation;
        if is_cancelled() {
            continue;
        }
        let Some(result) = worker.highlight(queued, &is_cancelled) else {
            continue;
        };
        if is_cancelled() {
            continue;
        }
        if sender.send(result).is_err() {
            return;
        }
        let _ = wake.send(());
    }
}

impl Worker {
    fn new(runtimes: RuntimeCache, windowed: bool) -> Self {
        Self {
            runtimes,
            document: None,
            document_id: None,
            language: None,
            windowed,
        }
    }

    fn highlight(
        &mut self,
        queued: Queued,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Option<SyntaxResult> {
        let key = queued.request.key;
        let (window, spans) = if queued.request.text.len_bytes() > MAX_FILE_BYTES {
            (key.top..key.end, Vec::new())
        } else {
            self.spans(key, &queued.request, is_cancelled)
        };
        if is_cancelled() {
            return None;
        }
        Some(SyntaxResult {
            key,
            generation: queued.generation,
            window,
            spans,
        })
    }

    fn spans(
        &mut self,
        key: SyntaxKey,
        request: &SyntaxRequest,
        is_cancelled: &dyn Fn() -> bool,
    ) -> (Range<usize>, Vec<SyntaxSpan>) {
        self.prepare(key);
        let Some(runtime) = self.runtimes.get(key.language) else {
            return (key.top..key.end, Vec::new());
        };
        let Some(document) = self.document.as_mut() else {
            return (key.top..key.end, Vec::new());
        };
        document.update_with_cancel(request, &runtime, is_cancelled)
    }

    fn prepare(&mut self, key: SyntaxKey) {
        if self.document_id == Some(key.document) && self.language == Some(key.language) {
            return;
        }
        let document = if self.windowed {
            Document::windowed(key.language, self.runtimes.clone())
        } else {
            Document::with_runtimes(key.language, self.runtimes.clone())
        };
        self.document = Some(document);
        self.document_id = Some(key.document);
        self.language = Some(key.language);
    }
}
