use super::request::{message_level, UiMessage};
use super::*;
use crate::protocol::Message;
use lsp_types::{MessageActionItem, ShowMessageRequestParams};

pub(super) struct PendingShowMessage {
    pub(super) key: ClientKey,
    pub(super) generation: u64,
    pub(super) id: RequestId,
    pub(super) actions: Vec<MessageActionItem>,
}

impl Manager {
    pub(super) fn start_show_message_request(
        &mut self,
        key: &ClientKey,
        id: RequestId,
        params: ShowMessageRequestParams,
    ) {
        let ShowMessageRequestParams {
            typ,
            message,
            actions,
        } = params;
        let actions = actions.unwrap_or_default();
        // A request with nothing to pick is a notification wearing a tie.
        // Neovim and Helix show it and answer null at once; making the user
        // press Enter over an empty choice list teaches them to ignore us.
        if actions.is_empty() {
            self.emit_message(
                key,
                UiMessage {
                    level: message_level(typ),
                    message,
                },
            );
            self.send_message_response(key, id, Value::Null);
            return;
        }
        let Some(client) = self.clients.get(key) else {
            return;
        };
        let generation = client.generation;
        self.next_show_message_request = self.next_show_message_request.wrapping_add(1);
        let request = self.next_show_message_request;
        self.pending_show_messages.insert(
            request,
            PendingShowMessage {
                key: key.clone(),
                generation,
                id,
                actions: actions.clone(),
            },
        );
        self.emit(LspEvent::ShowMessageRequest(ShowMessageRequestEvent {
            request,
            server: key.server.clone(),
            level: message_level(typ),
            message,
            actions: display_titles(&actions),
        }));
    }

    pub(super) fn reply_show_message_request(&mut self, request: u64, action: Option<usize>) {
        let Some(pending) = self.pending_show_messages.remove(&request) else {
            return;
        };
        // The server restarted while the prompt sat open. Its replacement
        // never asked, so it gets no answer to a question it did not pose.
        let current = self
            .clients
            .get(&pending.key)
            .is_some_and(|client| client.generation == pending.generation);
        if !current {
            return;
        }
        let value = reply_value(&pending.actions, action);
        self.send_message_response(&pending.key, pending.id, value);
    }

    pub(super) fn drop_show_messages_for(&mut self, key: &ClientKey) {
        self.pending_show_messages
            .retain(|_, pending| &pending.key != key);
    }

    fn send_message_response(&self, key: &ClientKey, id: RequestId, result: Value) {
        if let Some(client) = self.clients.get(key) {
            client.client.send(Message::response(id, result));
        }
    }
}

// Titles go on screen, reply values go to the server. Maps keep them apart:
// a title can repeat, a newline can hide in one, and collapsing both into
// the display string would answer a question the server never asked.
fn display_titles(actions: &[MessageActionItem]) -> Vec<String> {
    actions
        .iter()
        .map(|action| one_line_message(&action.title))
        .collect()
}

fn reply_value(actions: &[MessageActionItem], action: Option<usize>) -> Value {
    let Some(item) = action.and_then(|index| actions.get(index)) else {
        return Value::Null;
    };
    serde_json::to_value(item).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_types::MessageActionItemProperty;
    use std::collections::HashMap;

    fn action(title: &str) -> MessageActionItem {
        MessageActionItem {
            title: title.to_string(),
            properties: HashMap::new(),
        }
    }

    #[test]
    fn selected_action_keeps_its_extra_properties() {
        let mut item = action("Import build");
        item.properties.insert(
            "command".to_string(),
            MessageActionItemProperty::String("import".to_string()),
        );
        let value = reply_value(&[item], Some(0));
        assert_eq!(value["title"], "Import build");
        assert_eq!(value["command"], "import");
    }

    #[test]
    fn duplicate_titles_are_chosen_by_position_not_text() {
        let mut first = action("Retry");
        first
            .properties
            .insert("attempt".to_string(), MessageActionItemProperty::Integer(1));
        let mut second = action("Retry");
        second
            .properties
            .insert("attempt".to_string(), MessageActionItemProperty::Integer(2));
        let value = reply_value(&[first, second], Some(1));
        assert_eq!(value["attempt"], 2);
    }

    #[test]
    fn dismissal_and_stale_index_reply_null() {
        let actions = vec![action("Not now")];
        assert_eq!(reply_value(&actions, None), Value::Null);
        assert_eq!(reply_value(&actions, Some(9)), Value::Null);
    }

    #[test]
    fn titles_collapse_newlines_and_control_characters() {
        let titles = display_titles(&[action("Open\nthe log"), action("a\tb")]);
        assert_eq!(titles, ["Open the log", "a b"]);
    }
}
