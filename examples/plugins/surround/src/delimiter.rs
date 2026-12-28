#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family {
    open: &'static str,
    close: &'static str,
    suffix: &'static str,
    label: &'static str,
}

impl Family {
    pub const PARENS: Self = Self {
        open: "(",
        close: ")",
        suffix: "parens",
        label: "Parentheses",
    };
    pub const BRACKETS: Self = Self {
        open: "[",
        close: "]",
        suffix: "brackets",
        label: "Brackets",
    };
    pub const BRACES: Self = Self {
        open: "{",
        close: "}",
        suffix: "braces",
        label: "Braces",
    };
    pub const ANGLES: Self = Self {
        open: "<",
        close: ">",
        suffix: "angles",
        label: "Angles",
    };
    pub const DOUBLE_QUOTES: Self = Self {
        open: "\"",
        close: "\"",
        suffix: "double-quotes",
        label: "Double Quotes",
    };
    pub const SINGLE_QUOTES: Self = Self {
        open: "'",
        close: "'",
        suffix: "single-quotes",
        label: "Single Quotes",
    };
    pub const BACKTICKS: Self = Self {
        open: "`",
        close: "`",
        suffix: "backticks",
        label: "Backticks",
    };

    pub const ALL: [Self; 7] = [
        Self::PARENS,
        Self::BRACKETS,
        Self::BRACES,
        Self::ANGLES,
        Self::DOUBLE_QUOTES,
        Self::SINGLE_QUOTES,
        Self::BACKTICKS,
    ];

    pub const fn open(self) -> &'static str {
        self.open
    }

    pub const fn close(self) -> &'static str {
        self.close
    }

    pub const fn suffix(self) -> &'static str {
        self.suffix
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|family| token == family.open() || token == family.close())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Add,
    Change,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    GenericAdd,
    GenericChange,
    FixedAdd(Family),
    FixedChange(Family),
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub kind: CommandKind,
}

impl Command {
    const fn new(id: &'static str, kind: CommandKind) -> Self {
        Self { id, kind }
    }

    pub fn title(self) -> String {
        match self.kind {
            CommandKind::GenericAdd => "Surround Add".to_string(),
            CommandKind::GenericChange => "Surround Change".to_string(),
            CommandKind::FixedAdd(family) => format!("Surround Add {}", family.label),
            CommandKind::FixedChange(family) => format!("Surround Change {}", family.label),
            CommandKind::Delete => "Surround Delete".to_string(),
        }
    }

    pub fn description(self) -> String {
        match self.kind {
            CommandKind::GenericAdd => "Surround the target with a delimiter argument".to_string(),
            CommandKind::GenericChange => {
                "Change surrounding delimiters to a delimiter argument".to_string()
            }
            CommandKind::FixedAdd(family) => {
                format!("Surround the target with {}", family.label.to_lowercase())
            }
            CommandKind::FixedChange(family) => format!(
                "Change surrounding delimiters to {}",
                family.label.to_lowercase()
            ),
            CommandKind::Delete => "Delete the surrounding delimiter pair".to_string(),
        }
    }
}

pub const COMMANDS: [Command; 17] = [
    Command::new("add", CommandKind::GenericAdd),
    Command::new("change", CommandKind::GenericChange),
    Command::new("add-parens", CommandKind::FixedAdd(Family::PARENS)),
    Command::new("change-parens", CommandKind::FixedChange(Family::PARENS)),
    Command::new("add-brackets", CommandKind::FixedAdd(Family::BRACKETS)),
    Command::new(
        "change-brackets",
        CommandKind::FixedChange(Family::BRACKETS),
    ),
    Command::new("add-braces", CommandKind::FixedAdd(Family::BRACES)),
    Command::new("change-braces", CommandKind::FixedChange(Family::BRACES)),
    Command::new("add-angles", CommandKind::FixedAdd(Family::ANGLES)),
    Command::new("change-angles", CommandKind::FixedChange(Family::ANGLES)),
    Command::new(
        "add-double-quotes",
        CommandKind::FixedAdd(Family::DOUBLE_QUOTES),
    ),
    Command::new(
        "change-double-quotes",
        CommandKind::FixedChange(Family::DOUBLE_QUOTES),
    ),
    Command::new(
        "add-single-quotes",
        CommandKind::FixedAdd(Family::SINGLE_QUOTES),
    ),
    Command::new(
        "change-single-quotes",
        CommandKind::FixedChange(Family::SINGLE_QUOTES),
    ),
    Command::new("add-backticks", CommandKind::FixedAdd(Family::BACKTICKS)),
    Command::new(
        "change-backticks",
        CommandKind::FixedChange(Family::BACKTICKS),
    ),
    Command::new("delete", CommandKind::Delete),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keymap {
    pub command: &'static str,
    pub keys: &'static str,
}

impl Keymap {
    const fn new(command: &'static str, keys: &'static str) -> Self {
        Self { command, keys }
    }
}

pub const DEFAULT_KEYMAPS: [Keymap; 15] = [
    Keymap::new("add-parens", "<leader>u("),
    Keymap::new("add-brackets", "<leader>u["),
    Keymap::new("add-braces", "<leader>u{"),
    Keymap::new("add-angles", "<leader>u<lt>"),
    Keymap::new("add-double-quotes", "<leader>u\""),
    Keymap::new("add-single-quotes", "<leader>u'"),
    Keymap::new("add-backticks", "<leader>u`"),
    Keymap::new("change-parens", "<leader>U("),
    Keymap::new("change-brackets", "<leader>U["),
    Keymap::new("change-braces", "<leader>U{"),
    Keymap::new("change-angles", "<leader>U<lt>"),
    Keymap::new("change-double-quotes", "<leader>U\""),
    Keymap::new("change-single-quotes", "<leader>U'"),
    Keymap::new("change-backticks", "<leader>U`"),
    Keymap::new("delete", "<leader>ud"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    Text(&'a str),
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedCommand {
    pub operation: Operation,
    pub family: Option<Family>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchError {
    UnknownCommand,
    MissingDelimiter,
    InvalidDelimiter,
    UnsupportedDelimiter,
    UnexpectedArgument,
}

pub fn resolve(id: &str, args: &[Value<'_>]) -> Result<ResolvedCommand, DispatchError> {
    let command = COMMANDS
        .iter()
        .find(|command| command.id == id)
        .ok_or(DispatchError::UnknownCommand)?;
    match command.kind {
        CommandKind::GenericAdd => resolve_generic(Operation::Add, args),
        CommandKind::GenericChange => resolve_generic(Operation::Change, args),
        CommandKind::FixedAdd(family) => resolve_fixed(Operation::Add, Some(family), args),
        CommandKind::FixedChange(family) => resolve_fixed(Operation::Change, Some(family), args),
        CommandKind::Delete => resolve_fixed(Operation::Delete, None, args),
    }
}

fn resolve_generic(
    operation: Operation,
    args: &[Value<'_>],
) -> Result<ResolvedCommand, DispatchError> {
    let Some(first) = args.first() else {
        return Err(DispatchError::MissingDelimiter);
    };
    if args.len() != 1 {
        return Err(DispatchError::InvalidDelimiter);
    }
    let Value::Text(text) = first else {
        return Err(DispatchError::InvalidDelimiter);
    };
    let family = Family::from_token(text.trim()).ok_or(DispatchError::UnsupportedDelimiter)?;
    Ok(ResolvedCommand {
        operation,
        family: Some(family),
    })
}

fn resolve_fixed(
    operation: Operation,
    family: Option<Family>,
    args: &[Value<'_>],
) -> Result<ResolvedCommand, DispatchError> {
    if !args.is_empty() {
        return Err(DispatchError::UnexpectedArgument);
    }
    Ok(ResolvedCommand { operation, family })
}
