#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LeaderGroup {
    pub(crate) key: char,
    pub(crate) label: &'static str,
    pub(crate) visual: bool,
    pub(crate) commands: &'static [LeaderCommand],
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LeaderCommand {
    pub(crate) key: char,
    pub(crate) aliases: &'static [char],
    pub(crate) label: &'static str,
    pub(crate) command: &'static str,
}

const FIND_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'f',
        aliases: &['p'],
        label: "project files",
        command: "picker.files",
    },
    LeaderCommand {
        key: 'k',
        aliases: &[],
        label: "open buffers",
        command: "picker.buffers",
    },
    LeaderCommand {
        key: 'r',
        aliases: &[],
        label: "search and replace",
        command: "picker.replace",
    },
    LeaderCommand {
        key: 's',
        aliases: &[],
        label: "live grep",
        command: "picker.grep",
    },
    LeaderCommand {
        key: 'w',
        aliases: &[],
        label: "grep current word",
        command: "picker.grep_word",
    },
];

const CODE_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'a',
        aliases: &[],
        label: "code actions",
        command: "lsp.code_action",
    },
    LeaderCommand {
        key: 'f',
        aliases: &[],
        label: "format buffer",
        command: "edit.format",
    },
];

const EXPLORER_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'e',
        aliases: &[],
        label: "toggle explorer",
        command: "explorer.toggle",
    },
    LeaderCommand {
        key: 'f',
        aliases: &[],
        label: "focus explorer",
        command: "explorer.focus",
    },
    LeaderCommand {
        key: 'r',
        aliases: &[],
        label: "reveal current file",
        command: "explorer.reveal",
    },
    LeaderCommand {
        key: '-',
        aliases: &[],
        label: "open parent directory",
        command: "explorer.parent",
    },
];

const DIAGNOSTIC_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'd',
        aliases: &[],
        label: "show diagnostic at cursor",
        command: "diagnostic.show",
    },
    LeaderCommand {
        key: 'n',
        aliases: &[],
        label: "next diagnostic",
        command: "diagnostic.next",
    },
    LeaderCommand {
        key: 'p',
        aliases: &[],
        label: "previous diagnostic",
        command: "diagnostic.previous",
    },
    LeaderCommand {
        key: 'l',
        aliases: &[],
        label: "open diagnostics list",
        command: "quickfix.open",
    },
];

const SYMBOL_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 's',
        aliases: &[],
        label: "document symbols",
        command: "picker.symbols",
    },
    LeaderCommand {
        key: 'w',
        aliases: &[],
        label: "workspace symbols",
        command: "picker.workspace_symbols",
    },
];

const RENAME_COMMANDS: &[LeaderCommand] = &[LeaderCommand {
    key: 'n',
    aliases: &[],
    label: "rename symbol",
    command: "lsp.rename",
}];

const TASK_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'c',
        aliases: &[],
        label: "cancel task",
        command: "task.cancel",
    },
    LeaderCommand {
        key: 'l',
        aliases: &[],
        label: "list tasks",
        command: "task.list",
    },
    LeaderCommand {
        key: 'o',
        aliases: &[],
        label: "show task output",
        command: "task.output",
    },
    LeaderCommand {
        key: 'q',
        aliases: &[],
        label: "open quickfix list",
        command: "quickfix.open",
    },
    LeaderCommand {
        key: 'r',
        aliases: &[],
        label: "rerun task",
        command: "task.rerun",
    },
    LeaderCommand {
        key: 't',
        aliases: &[],
        label: "toggle terminal",
        command: "terminal.toggle",
    },
];

const GIT_COMMANDS: &[LeaderCommand] = &[
    LeaderCommand {
        key: 'd',
        aliases: &[],
        label: "show buffer diff",
        command: "git.diff",
    },
    LeaderCommand {
        key: 'p',
        aliases: &[],
        label: "preview hunk",
        command: "git.preview_hunk",
    },
    LeaderCommand {
        key: 's',
        aliases: &[],
        label: "stage hunk",
        command: "git.stage_hunk",
    },
    LeaderCommand {
        key: 'S',
        aliases: &[],
        label: "stage buffer",
        command: "git.stage_buffer",
    },
    LeaderCommand {
        key: 'u',
        aliases: &[],
        label: "unstage hunk",
        command: "git.undo_stage",
    },
    LeaderCommand {
        key: 'n',
        aliases: &[],
        label: "next conflict",
        command: "git.next_conflict",
    },
    LeaderCommand {
        key: 'N',
        aliases: &[],
        label: "previous conflict",
        command: "git.previous_conflict",
    },
    LeaderCommand {
        key: 'o',
        aliases: &[],
        label: "take ours",
        command: "git.take_ours",
    },
    LeaderCommand {
        key: 't',
        aliases: &[],
        label: "take theirs",
        command: "git.take_theirs",
    },
    LeaderCommand {
        key: 'b',
        aliases: &[],
        label: "take both",
        command: "git.take_both",
    },
];

pub(crate) const LEADER_GROUPS: &[LeaderGroup] = &[
    LeaderGroup {
        key: 'c',
        label: "code tools",
        visual: true,
        commands: CODE_COMMANDS,
    },
    LeaderGroup {
        key: 'd',
        label: "diagnostics",
        visual: false,
        commands: DIAGNOSTIC_COMMANDS,
    },
    LeaderGroup {
        key: 'e',
        label: "explorer",
        visual: false,
        commands: EXPLORER_COMMANDS,
    },
    LeaderGroup {
        key: 'f',
        label: "find",
        visual: true,
        commands: FIND_COMMANDS,
    },
    LeaderGroup {
        key: 'r',
        label: "rename",
        visual: false,
        commands: RENAME_COMMANDS,
    },
    LeaderGroup {
        key: 's',
        label: "symbols",
        visual: false,
        commands: SYMBOL_COMMANDS,
    },
    LeaderGroup {
        key: 't',
        label: "tasks and terminal",
        visual: false,
        commands: TASK_COMMANDS,
    },
    LeaderGroup {
        key: 'v',
        label: "git actions",
        visual: false,
        commands: GIT_COMMANDS,
    },
];
