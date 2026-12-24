use super::App;

impl App {
    #[cfg(test)]
    pub(crate) fn prewarm_syntax(&mut self) {
        self.refresh_syntax();
    }

    pub(crate) fn start_syntax_prewarm(&mut self) {
        let Some(request) = self.editor.syntax_request() else {
            return;
        };
        self.queue_syntax_request(request);
    }
}

#[cfg(test)]
mod tests;
