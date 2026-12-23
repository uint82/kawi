use kawi_syntax::{LanguageId, SyntaxKey, SyntaxRequest, SyntaxResult, SyntaxService};
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

#[derive(Default)]
pub(super) struct PreviewSyntax {
    service: Option<SyntaxService>,
    target: Option<PathBuf>,
    document: u64,
    revision: u64,
    text: Option<Rope>,
    request: Option<u64>,
}

impl PreviewSyntax {
    pub(super) fn new(wake: Sender<()>) -> Self {
        Self {
            service: Some(SyntaxService::with_windowed_wake(wake)),
            ..Self::default()
        }
    }

    pub(super) fn detach(&mut self) {
        if let Some(service) = self.service.as_mut() {
            service.detach();
        }
    }

    pub(super) fn matches(&self, path: &Path) -> bool {
        self.target.as_deref() == Some(path)
    }

    pub(super) fn cancel(&mut self) {
        self.request = None;
        if let Some(service) = self.service.as_ref() {
            service.cancel();
        }
    }

    pub(super) fn submit(
        &mut self,
        path: &Path,
        language: Option<LanguageId>,
        text: Rope,
        top: usize,
        end: usize,
    ) -> Option<u64> {
        self.observe(path, &text);
        let Some(language) = language else {
            self.cancel();
            return None;
        };
        let service = self.service.as_ref()?;
        let revision = self.revision;
        let generation = service.submit(SyntaxRequest {
            key: SyntaxKey {
                document: self.document,
                revision,
                top,
                end,
                language,
            },
            base_revision: revision,
            edits: Vec::new(),
            text,
        });
        self.request = Some(generation);
        Some(generation)
    }

    pub(super) fn poll(&mut self) -> Option<SyntaxResult> {
        loop {
            let result = self.service.as_ref()?.try_recv()?;
            if Some(result.generation) != self.request {
                continue;
            }
            self.request = None;
            return Some(result);
        }
    }

    fn observe(&mut self, path: &Path, text: &Rope) {
        if !self.matches(path) {
            self.target = Some(path.to_path_buf());
            self.document = self.document.saturating_add(1);
            self.revision = 1;
            self.text = Some(text.clone());
            self.cancel();
            return;
        }
        if self.text.as_ref() != Some(text) {
            self.revision = self.revision.saturating_add(1);
            self.text = Some(text.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn submit(syntax: &mut PreviewSyntax, path: &str, text: &str, language: Option<LanguageId>) {
        syntax.submit(Path::new(path), language, Rope::from_str(text), 0, 1);
    }

    #[test]
    fn same_file_keeps_document_and_revision() {
        let mut syntax = PreviewSyntax::default();
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        let document = syntax.document;
        let revision = syntax.revision;
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        assert_eq!(syntax.document, document);
        assert_eq!(syntax.revision, revision);
    }

    #[test]
    fn same_file_text_change_advances_revision_only() {
        let mut syntax = PreviewSyntax::default();
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        let document = syntax.document;
        let revision = syntax.revision;
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n//\n",
            Some(LanguageId::Rust),
        );
        assert_eq!(syntax.document, document);
        assert_eq!(syntax.revision, revision + 1);
    }

    #[test]
    fn another_file_advances_document_and_resets_revision() {
        let mut syntax = PreviewSyntax::default();
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        let document = syntax.document;
        submit(
            &mut syntax,
            "b.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        assert_eq!(syntax.document, document + 1);
        assert_eq!(syntax.revision, 1);
    }

    #[test]
    fn unsupported_file_cancels_pending_syntax() {
        let (wake, _) = mpsc::channel();
        let mut syntax = PreviewSyntax::new(wake);
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        assert!(syntax.request.is_some());
        submit(&mut syntax, "a.txt", "plain\n", None);
        assert!(syntax.request.is_none());
    }

    #[test]
    fn cancel_clears_pending_request() {
        let (wake, _) = mpsc::channel();
        let mut syntax = PreviewSyntax::new(wake);
        submit(
            &mut syntax,
            "a.rs",
            "fn main() {}\n",
            Some(LanguageId::Rust),
        );
        assert!(syntax.request.is_some());
        syntax.cancel();
        assert!(syntax.request.is_none());
    }
}
