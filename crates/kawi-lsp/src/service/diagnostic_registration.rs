use super::*;
use anyhow::Context;
use lsp_types::{
    DiagnosticRegistrationOptions, DocumentFilter, DocumentSelector, RegistrationParams,
    Unregistration,
};
use serde::Deserialize;
use std::collections::BTreeSet;

const DIAGNOSTIC_METHOD: &str = "textDocument/diagnostic";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicDiagnostic {
    identifier: Option<String>,
    workspace_diagnostics: bool,
    selector: Option<DocumentSelector>,
}

#[derive(Deserialize)]
struct CompatibleUnregistrationParams {
    #[serde(alias = "unregistrations")]
    unregisterations: Vec<Unregistration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DiagnosticRegistration {
    id: String,
    diagnostic: DynamicDiagnostic,
}

impl DynamicDiagnostic {
    fn from_options(options: DiagnosticRegistrationOptions) -> Result<Self> {
        let selector = options.text_document_registration_options.document_selector;
        validate_selector(selector.as_ref())?;
        Ok(Self {
            identifier: options.diagnostic_options.identifier,
            workspace_diagnostics: options.diagnostic_options.workspace_diagnostics,
            selector,
        })
    }

    fn matches(&self, path: &Path, document: &Document) -> bool {
        self.selector
            .as_ref()
            .is_none_or(|selector| selector_matches(selector, path, document))
    }
}

impl ClientState {
    pub(super) fn pull_providers(
        &self,
        path: &Path,
        document: &Document,
    ) -> BTreeSet<Option<String>> {
        let mut providers = BTreeSet::new();
        if self.support.pull_diagnostics {
            providers.insert(self.diagnostic_identifier.clone());
        }
        for registration in self.dynamic_diagnostics.values() {
            if registration.matches(path, document) {
                providers.insert(registration.identifier.clone());
            }
        }
        providers
    }

    pub(super) fn workspace_providers(&self) -> BTreeSet<Option<String>> {
        let mut providers = BTreeSet::new();
        if self.support.workspace_diagnostics {
            providers.insert(self.diagnostic_identifier.clone());
        }
        for registration in self.dynamic_diagnostics.values() {
            if registration.workspace_diagnostics {
                providers.insert(registration.identifier.clone());
            }
        }
        providers
    }

    pub(super) fn has_pull_diagnostics(&self) -> bool {
        self.support.pull_diagnostics || !self.dynamic_diagnostics.is_empty()
    }

    pub(super) fn has_workspace_diagnostics(&self) -> bool {
        self.support.workspace_diagnostics
            || self
                .dynamic_diagnostics
                .values()
                .any(|registration| registration.workspace_diagnostics)
    }
}

impl Manager {
    pub(super) fn register_capability(
        &mut self,
        key: &ClientKey,
        params: Option<Value>,
    ) -> Result<bool> {
        let registrations = parse_diagnostic_registrations(params)?;
        let Some(client) = self.clients.get_mut(key) else {
            return Ok(false);
        };
        let mut changed = false;
        for registration in registrations {
            if client.dynamic_diagnostics.get(&registration.id) == Some(&registration.diagnostic) {
                continue;
            }
            client
                .dynamic_diagnostics
                .insert(registration.id, registration.diagnostic);
            changed = true;
        }
        Ok(changed)
    }

    pub(super) fn unregister_capability(
        &mut self,
        key: &ClientKey,
        params: Option<Value>,
    ) -> Result<bool> {
        let unregistrations = parse_diagnostic_unregistrations(params)?;
        let Some(client) = self.clients.get_mut(key) else {
            return Ok(false);
        };
        let mut changed = false;
        for registration in unregistrations {
            if registration.method != DIAGNOSTIC_METHOD {
                continue;
            }
            changed |= client
                .dynamic_diagnostics
                .remove(&registration.id)
                .is_some();
        }
        Ok(changed)
    }

    pub(super) fn diagnostic_registration_changed(&mut self, key: &ClientKey) {
        let is_ready = self
            .clients
            .get(key)
            .is_some_and(|client| client.status == ServerState::Ready);
        if !is_ready {
            return;
        }
        self.reset_client_pull_diagnostics(key);
        self.reset_client_workspace_diagnostics(key);
        self.emit_diagnostic_mode(key);
        self.schedule_all_diagnostics();
    }
}

fn parse_diagnostic_registrations(params: Option<Value>) -> Result<Vec<DiagnosticRegistration>> {
    let params = serde_json::from_value::<RegistrationParams>(params.unwrap_or(Value::Null))
        .context("invalid registration params")?;
    params
        .registrations
        .into_iter()
        .filter(|registration| registration.method == DIAGNOSTIC_METHOD)
        .map(|registration| {
            let options = registration
                .register_options
                .context("diagnostic registration has no options")?;
            let options = serde_json::from_value::<DiagnosticRegistrationOptions>(options)
                .context("invalid diagnostic registration options")?;
            Ok(DiagnosticRegistration {
                id: registration.id,
                diagnostic: DynamicDiagnostic::from_options(options)?,
            })
        })
        .collect()
}

fn parse_diagnostic_unregistrations(params: Option<Value>) -> Result<Vec<Unregistration>> {
    let params =
        serde_json::from_value::<CompatibleUnregistrationParams>(params.unwrap_or(Value::Null))
            .context("invalid unregistration params")?;
    Ok(params.unregisterations)
}

fn validate_selector(selector: Option<&DocumentSelector>) -> Result<()> {
    let Some(selector) = selector else {
        return Ok(());
    };
    if selector.is_empty() {
        anyhow::bail!("diagnostic registration has an empty document selector");
    }
    for filter in selector {
        if filter.language.is_none() && filter.scheme.is_none() && filter.pattern.is_none() {
            anyhow::bail!("diagnostic registration has an empty document filter");
        }
    }
    Ok(())
}

fn selector_matches(selector: &DocumentSelector, path: &Path, document: &Document) -> bool {
    selector
        .iter()
        .any(|filter| filter_matches(filter, path, document))
}

fn filter_matches(filter: &DocumentFilter, path: &Path, document: &Document) -> bool {
    if let Some(language) = filter.language.as_deref() {
        if language != document.language_id {
            return false;
        }
    }
    if let Some(scheme) = filter.scheme.as_deref() {
        if document.uri.scheme().map(|scheme| scheme.as_str()) != Some(scheme) {
            return false;
        }
    }
    if let Some(pattern) = filter.pattern.as_deref() {
        if !glob_matches(pattern, &path.to_string_lossy()) {
            return false;
        }
    }
    true
}

fn glob_matches(pattern: &str, text: &str) -> bool {
    expand_braces(pattern).iter().any(|pattern| {
        segments_match(
            &pattern.split('/').collect::<Vec<_>>(),
            &text.split('/').collect::<Vec<_>>(),
        )
    })
}

fn segments_match(pattern: &[&str], text: &[&str]) -> bool {
    match pattern.split_first() {
        Some((&"**", rest)) => (0..=text.len()).any(|skip| segments_match(rest, &text[skip..])),
        Some((segment, rest)) => {
            let Some((first, tail)) = text.split_first() else {
                return false;
            };
            segment_matches(segment, first) && segments_match(rest, tail)
        }
        None => text.is_empty(),
    }
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_string()];
    };
    let Some(close) = matching_brace(pattern, open) else {
        return vec![pattern.to_string()];
    };
    let prefix = &pattern[..open];
    let suffix = &pattern[close + 1..];
    split_alternatives(&pattern[open + 1..close])
        .into_iter()
        .flat_map(|alternative| expand_braces(&format!("{prefix}{alternative}{suffix}")))
        .collect()
}

fn matching_brace(pattern: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, character) in pattern
        .char_indices()
        .skip_while(|(index, _)| *index < open)
    {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_alternatives(body: &str) -> Vec<&str> {
    let mut alternatives = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, character) in body.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                alternatives.push(&body[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    alternatives.push(&body[start..]);
    alternatives
}

enum SegmentToken {
    Star,
    Any,
    Literal(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

fn segment_matches(pattern: &str, text: &str) -> bool {
    let tokens = segment_tokens(pattern);
    let text: Vec<char> = text.chars().collect();
    let mut token = 0;
    let mut index = 0;
    let mut star = None;
    let mut star_text = 0;
    while index < text.len() {
        if token < tokens.len() && token_matches(&tokens[token], text[index]) {
            token += 1;
            index += 1;
        } else if token < tokens.len() && matches!(tokens[token], SegmentToken::Star) {
            star = Some(token);
            star_text = index;
            token += 1;
        } else if let Some(star_token) = star {
            token = star_token + 1;
            star_text += 1;
            index = star_text;
        } else {
            return false;
        }
    }
    while token < tokens.len() && matches!(tokens[token], SegmentToken::Star) {
        token += 1;
    }
    token == tokens.len()
}

fn segment_tokens(pattern: &str) -> Vec<SegmentToken> {
    let characters: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        match characters[index] {
            '*' => {
                while characters.get(index) == Some(&'*') {
                    index += 1;
                }
                tokens.push(SegmentToken::Star);
            }
            '?' => {
                tokens.push(SegmentToken::Any);
                index += 1;
            }
            '[' => {
                let Some(close) = characters[index + 1..]
                    .iter()
                    .position(|character| *character == ']')
                    .map(|offset| index + 1 + offset)
                else {
                    tokens.push(SegmentToken::Literal('['));
                    index += 1;
                    continue;
                };
                tokens.push(class_token(&characters[index + 1..close]));
                index = close + 1;
            }
            character => {
                tokens.push(SegmentToken::Literal(character));
                index += 1;
            }
        }
    }
    tokens
}

fn class_token(characters: &[char]) -> SegmentToken {
    let (negated, characters) = match characters {
        ['!' | '^', rest @ ..] => (true, rest),
        characters => (false, characters),
    };
    let mut ranges = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        if index + 2 < characters.len() && characters[index + 1] == '-' {
            ranges.push((characters[index], characters[index + 2]));
            index += 3;
        } else {
            ranges.push((characters[index], characters[index]));
            index += 1;
        }
    }
    SegmentToken::Class { negated, ranges }
}

fn token_matches(token: &SegmentToken, character: char) -> bool {
    match token {
        SegmentToken::Star => false,
        SegmentToken::Any => true,
        SegmentToken::Literal(expected) => character == *expected,
        SegmentToken::Class { negated, ranges } => {
            let matched = ranges
                .iter()
                .any(|(start, end)| (*start..=*end).contains(&character));
            matched != *negated
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_honors_double_star_segments() {
        assert!(glob_matches("**/*.rs", "/project/src/lib.rs"));
        assert!(!glob_matches("**/*.rs", "/project/src/lib.ts"));
    }

    #[test]
    fn glob_expands_braces_and_negated_classes() {
        assert!(glob_matches("**/*.{ts,tsx}", "/project/a.tsx"));
        assert!(glob_matches("**/[!a]*.rs", "/project/lib.rs"));
    }
}
