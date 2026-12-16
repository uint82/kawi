use crossterm::event::KeyEvent;

use kawi_lsp::ShowMessageRequestEvent;

use super::lsp::message_diagnostic;
use super::lsp_menu::{menu_key, MenuKey, MenuSelection};
use super::App;

pub(super) struct ShowMessageSession {
    event: ShowMessageRequestEvent,
    selection: MenuSelection,
}

enum ShowMessageOutcome {
    Consumed,
    Cancel,
    Accept(Option<usize>),
}

impl ShowMessageSession {
    pub(super) fn new(event: ShowMessageRequestEvent) -> Self {
        Self {
            selection: MenuSelection::new(event.actions.len(), None),
            event,
        }
    }

    pub(super) fn items(&self) -> &[String] {
        &self.event.actions
    }

    pub(super) fn selected(&self) -> Option<usize> {
        self.selection.selected()
    }

    fn handle_key(&mut self, key: KeyEvent) -> ShowMessageOutcome {
        match menu_key(key) {
            MenuKey::Cancel => ShowMessageOutcome::Cancel,
            MenuKey::Move(delta) => {
                self.selection.move_by(delta);
                ShowMessageOutcome::Consumed
            }
            MenuKey::Accept => ShowMessageOutcome::Accept(self.selection.selected()),
            MenuKey::Other => ShowMessageOutcome::Consumed,
        }
    }
}

impl App {
    // The question goes on the message row, the choices at the bottom of
    // the pane. Splitting them keeps the completion renderer untouched:
    // a server prompt is a menu with a caption, not a new widget.
    pub(super) fn activate_show_message(&mut self, event: ShowMessageRequestEvent) {
        self.show_diagnostic(message_diagnostic(
            &event.server,
            event.level,
            &event.message,
        ));
        self.message_prompt = Some(ShowMessageSession::new(event));
    }

    pub(super) fn handle_message_prompt_key(&mut self, key: KeyEvent) -> anyhow::Result<bool> {
        let Some(mut session) = self.message_prompt.take() else {
            return Ok(false);
        };
        match session.handle_key(key) {
            ShowMessageOutcome::Consumed => {
                self.message_prompt = Some(session);
            }
            ShowMessageOutcome::Cancel => self.answer_show_message(&session, None),
            ShowMessageOutcome::Accept(choice) => self.answer_show_message(&session, choice),
        }
        Ok(false)
    }

    // A failed send means the server is gone. Nobody is waiting on the
    // answer, so there is nothing to report and no prompt worth keeping.
    pub(super) fn answer_show_message(
        &mut self,
        session: &ShowMessageSession,
        choice: Option<usize>,
    ) {
        let _ = self.lsp.show_message_reply(session.event.request, choice);
        self.activate_next_show_message();
    }

    pub(super) fn activate_next_show_message(&mut self) {
        if let Some(event) = self.lsp.take_show_message_request() {
            self.activate_show_message(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Flavor;
    use crossterm::event::{KeyCode, KeyModifiers};
    use kawi_buffer::Buffer;
    use kawi_lsp::{LspEvent, MessageLevel};

    fn event(request: u64) -> ShowMessageRequestEvent {
        ShowMessageRequestEvent {
            request,
            server: "fake".to_string(),
            level: MessageLevel::Info,
            message: "Import the build?".to_string(),
            actions: vec![
                "Import build".to_string(),
                "Not now".to_string(),
                "Do not show again".to_string(),
            ],
        }
    }

    #[test]
    fn arrow_keys_move_the_choice_and_wrap_at_the_end() {
        let mut session = ShowMessageSession::new(event(1));
        assert!(matches!(
            session.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
            ShowMessageOutcome::Consumed
        ));
        assert_eq!(session.selected(), Some(1));
        session.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        session.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(session.selected(), Some(0));
    }

    #[test]
    fn enter_accepts_the_highlighted_choice() {
        let mut session = ShowMessageSession::new(event(1));
        session.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert!(matches!(
            session.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            ShowMessageOutcome::Accept(Some(1))
        ));
    }

    #[test]
    fn escape_cancels_the_prompt() {
        let mut session = ShowMessageSession::new(event(1));
        assert!(matches!(
            session.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            ShowMessageOutcome::Cancel
        ));
    }

    #[test]
    fn unrelated_keys_are_consumed_without_answering() {
        let mut session = ShowMessageSession::new(event(1));
        assert!(matches!(
            session.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
            ShowMessageOutcome::Consumed
        ));
        assert_eq!(session.selected(), Some(0));
    }

    #[test]
    fn answering_one_prompt_activates_the_next_queued_request() {
        let mut app = App::new(Buffer::from_string("one\n"), Flavor::Vim);
        app.lsp.apply_event(LspEvent::ShowMessageRequest(event(2)));
        app.activate_show_message(event(1));
        assert_eq!(
            app.message_prompt
                .as_ref()
                .map(|session| session.event.request),
            Some(1)
        );
        let session = app.message_prompt.take().expect("session");
        app.answer_show_message(&session, Some(0));
        assert_eq!(
            app.message_prompt
                .as_ref()
                .map(|session| session.event.request),
            Some(2)
        );
    }

    #[test]
    fn prompt_caption_keeps_the_request_severity() {
        let mut app = App::new(Buffer::from_string("one\n"), Flavor::Vim);
        let mut event = event(1);
        event.level = MessageLevel::Error;
        app.activate_show_message(event);
        assert_eq!(app.last_message(), Some("fake: Import the build?"));
        assert_eq!(
            app.last_message_severity(),
            kawi_tui::frame::MessageSeverity::Error
        );
    }

    #[test]
    fn enter_closes_the_prompt_through_the_app_key_path() {
        let mut app = App::new(Buffer::from_string("one\n"), Flavor::Vim);
        app.activate_show_message(event(1));
        app.handle_message_prompt_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("key");
        assert!(app.message_prompt.is_none());
    }
}
