use kawi_editor::Action;

pub(crate) use crate::keymap::defaults::{LeaderGroup, LEADER_GROUPS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeaderPath {
    Root,
    Group(&'static LeaderGroup),
}

pub(crate) fn group(key: char) -> Option<&'static LeaderGroup> {
    LEADER_GROUPS.iter().find(|group| group.key == key)
}

pub(crate) fn groups(visual: bool) -> impl Iterator<Item = &'static LeaderGroup> {
    LEADER_GROUPS
        .iter()
        .filter(move |group| !visual || group.visual)
}

pub(crate) fn action(path: LeaderPath, key: char) -> Option<Action> {
    let LeaderPath::Group(group) = path else {
        return None;
    };
    let command = group
        .commands
        .iter()
        .find(|command| command.key == key || command.aliases.contains(&key))?;
    crate::command::builtin_action(command.command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn groups_cover_the_leader_prefixes() {
        let keys: Vec<char> = LEADER_GROUPS.iter().map(|group| group.key).collect();
        assert_eq!(keys, ['c', 'd', 'e', 'f', 'r', 's', 't', 'v']);
    }

    #[test]
    fn visual_groups_are_limited_to_supported_actions() {
        let keys: Vec<char> = groups(true).map(|group| group.key).collect();
        assert_eq!(keys, ['c', 'f']);
    }

    #[test]
    fn project_file_alias_resolves() {
        let path = LeaderPath::Group(group('f').expect("find group"));
        assert_eq!(action(path, 'p'), Some(Action::OpenFilePicker));
    }

    #[test]
    fn symbols_use_the_s_group() {
        let path = LeaderPath::Group(group('s').expect("symbols group"));
        assert_eq!(action(path, 's'), Some(Action::OpenDocumentSymbols));
        assert_eq!(action(path, 'w'), Some(Action::OpenWorkspaceSymbols));
    }

    #[test]
    fn diagnostics_use_the_d_group() {
        let path = LeaderPath::Group(group('d').expect("diagnostics group"));
        assert_eq!(action(path, 'd'), Some(Action::ShowDiagnostic));
        assert_eq!(action(path, 'n'), Some(Action::DiagnosticNext));
        assert_eq!(action(path, 'p'), Some(Action::DiagnosticPrev));
        assert_eq!(action(path, 'l'), Some(Action::QuickfixOpen));
    }

    #[test]
    fn explorer_commands_resolve() {
        let path = LeaderPath::Group(group('e').expect("explorer group"));
        assert_eq!(action(path, 'e'), Some(Action::ToggleExplorer));
        assert_eq!(action(path, 'f'), Some(Action::FocusExplorer));
        assert_eq!(action(path, 'r'), Some(Action::RevealInExplorer));
        assert_eq!(action(path, '-'), Some(Action::OpenParentDirectory));
    }

    #[test]
    fn unknown_commands_do_not_resolve() {
        let path = LeaderPath::Group(group('f').expect("find group"));
        assert_eq!(action(path, 'x'), None);
        assert_eq!(action(LeaderPath::Root, 'f'), None);
    }

    #[test]
    fn every_command_and_alias_resolves() {
        for group in LEADER_GROUPS {
            let path = LeaderPath::Group(group);
            for command in group.commands {
                let expected = crate::command::builtin_action(command.command);
                assert!(expected.is_some());
                assert_eq!(action(path, command.key), expected);
                for alias in command.aliases {
                    assert_eq!(action(path, *alias), expected);
                }
            }
        }
    }

    #[test]
    fn group_keys_and_aliases_are_unique() {
        for group in LEADER_GROUPS {
            let mut keys = HashSet::new();
            for command in group.commands {
                assert!(
                    keys.insert(command.key),
                    "duplicate leader key {} in group {}",
                    command.key,
                    group.key
                );
                for alias in command.aliases {
                    assert!(
                        keys.insert(*alias),
                        "duplicate leader alias {} in group {}",
                        alias,
                        group.key
                    );
                }
            }
        }
    }
}
