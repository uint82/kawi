use kawi_plugin::Capability;

pub(crate) const EDITOR_READ_UI: &[Capability] = &[Capability::EditorRead, Capability::UiMessage];
pub(crate) const DIAGNOSTICS_READ_UI: &[Capability] =
    &[Capability::DiagnosticsRead, Capability::UiMessage];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Behavior {
    Echo,
    HostCall,
    MultiCall,
    EditorWrite,
    Trap,
    TrapThenRecover,
    Timeout,
    MemoryLimit,
    TableLimit,
    StackLimit,
    HashMismatch,
    UngrantedImport,
    OverImport,
    OversizeComponent,
    DiagnosticsLarge,
    AllImports,
    EventWrite,
    MidCodepoint,
    ControlText,
    NetworkProbe,
    NetworkProbeHeavy,
    EventBufferChanged,
    EventBufferOpened,
    EventFileOpened,
    EventBufferClosed,
    EventFileSaved,
    EventModeChanged,
    EventDiagnosticsChanged,
    Trim,
    FuzzyFinder,
    Surround,
}

impl Behavior {
    pub(crate) fn wasm_component(self) -> &'static str {
        match self {
            Self::Echo => "echo.wasm",
            Self::HostCall => "editor-host.wasm",
            Self::MultiCall => "multi-import.wasm",
            Self::EditorWrite => "editor-write.wasm",
            Self::Trap | Self::TrapThenRecover => "trap-once.wasm",
            Self::Timeout => "loop.wasm",
            Self::MemoryLimit => "memory-limit.wasm",
            Self::TableLimit => "table-limit.wasm",
            Self::StackLimit => "stack-limit.wasm",
            Self::HashMismatch | Self::OversizeComponent => "echo.wasm",
            Self::DiagnosticsLarge => "diagnostics-large.wasm",
            Self::AllImports => "all-imports.wasm",
            Self::EventWrite => "events-write.wasm",
            Self::MidCodepoint => "editor-write-mid.wasm",
            Self::ControlText => "control-text.wasm",
            Self::NetworkProbe | Self::NetworkProbeHeavy => "network.wasm",
            Self::UngrantedImport | Self::OverImport => "editor-host.wasm",
            Self::EventBufferChanged
            | Self::EventBufferOpened
            | Self::EventFileOpened
            | Self::EventBufferClosed
            | Self::EventFileSaved
            | Self::EventModeChanged
            | Self::EventDiagnosticsChanged => "events.wasm",
            Self::Trim => "trim.wasm",
            Self::FuzzyFinder => "fuzzy-finder.wasm",
            Self::Surround => "surround.wasm",
        }
    }

    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::HostCall => "read",
            Self::DiagnosticsLarge => "diagnostics",
            Self::ControlText => "control",
            Self::NetworkProbe => "connect",
            Self::Trim => "trim",
            Self::FuzzyFinder => "find-files",
            Self::Surround => "add",
            Self::Trap | Self::TrapThenRecover => "ping",
            _ => "ping",
        }
    }

    pub(crate) fn trap_command(self) -> &'static str {
        "trap"
    }

    pub(crate) fn requests(self) -> &'static [Capability] {
        match self {
            Self::Echo => &[],
            Self::HostCall => &[Capability::EditorRead],
            Self::MultiCall => &[
                Capability::EditorRead,
                Capability::UiMessage,
                Capability::DiagnosticsPublish,
            ],
            Self::EditorWrite => &[Capability::EditorWrite],
            Self::Trap
            | Self::TrapThenRecover
            | Self::Timeout
            | Self::MemoryLimit
            | Self::TableLimit
            | Self::StackLimit
            | Self::HashMismatch
            | Self::OverImport
            | Self::OversizeComponent => &[],
            Self::DiagnosticsLarge => &[Capability::DiagnosticsPublish],
            Self::AllImports => &[
                Capability::EditorRead,
                Capability::EditorWrite,
                Capability::UiMessage,
                Capability::DiagnosticsPublish,
            ],
            Self::EventWrite => &[
                Capability::EditorRead,
                Capability::EditorWrite,
                Capability::UiMessage,
            ],
            Self::MidCodepoint => &[Capability::EditorWrite],
            Self::ControlText => &[Capability::UiMessage, Capability::DiagnosticsPublish],
            Self::NetworkProbe | Self::NetworkProbeHeavy => &[
                Capability::NetConnect,
                Capability::FsRead,
                Capability::FsWrite,
            ],
            Self::UngrantedImport => &[Capability::EditorRead],
            Self::EventDiagnosticsChanged => DIAGNOSTICS_READ_UI,
            Self::Trim => &[
                Capability::EditorRead,
                Capability::EditorWrite,
                Capability::UiMessage,
            ],
            Self::FuzzyFinder => &[
                Capability::EditorCommands,
                Capability::EditorKeymaps,
                Capability::UiMessage,
                Capability::UiOverlay,
                Capability::ProcessSpawn,
                Capability::FsRead,
                Capability::EditorBuffersWrite,
                Capability::EditorWindows,
                Capability::EditorBuffers,
                Capability::EditorControl,
            ],
            Self::Surround => &[
                Capability::EditorCommands,
                Capability::EditorKeymaps,
                Capability::EditorRead,
                Capability::EditorWrite,
                Capability::EditorControl,
                Capability::UiMessage,
            ],
            Self::EventBufferChanged
            | Self::EventBufferOpened
            | Self::EventFileOpened
            | Self::EventBufferClosed
            | Self::EventFileSaved
            | Self::EventModeChanged => EDITOR_READ_UI,
        }
    }

    pub(crate) fn expects_load_warning(self) -> bool {
        matches!(self, Self::HashMismatch | Self::OversizeComponent)
    }

    pub(crate) fn oversizes_component(self) -> bool {
        self == Self::OversizeComponent
    }

    pub(crate) fn is_network(self) -> bool {
        matches!(self, Self::NetworkProbe | Self::NetworkProbeHeavy)
    }

    pub(crate) fn trim_text(self) -> Option<&'static str> {
        (self == Self::Trim).then_some("é  \nbeta\t\n")
    }

    pub(crate) fn event(self) -> Option<&'static str> {
        match self {
            Self::EventBufferChanged => Some("buffer_changed"),
            Self::EventBufferOpened => Some("buffer_opened"),
            Self::EventFileOpened => Some("file_opened"),
            Self::EventBufferClosed => Some("buffer_closed"),
            Self::EventFileSaved => Some("file_saved"),
            Self::EventModeChanged => Some("mode_changed"),
            Self::EventDiagnosticsChanged => Some("diagnostics_changed"),
            Self::EventWrite => Some("buffer_changed"),
            Self::Echo
            | Self::HostCall
            | Self::MultiCall
            | Self::EditorWrite
            | Self::Trap
            | Self::TrapThenRecover
            | Self::Timeout
            | Self::MemoryLimit
            | Self::TableLimit
            | Self::StackLimit
            | Self::HashMismatch
            | Self::UngrantedImport
            | Self::OverImport
            | Self::OversizeComponent
            | Self::DiagnosticsLarge
            | Self::AllImports
            | Self::MidCodepoint
            | Self::ControlText
            | Self::NetworkProbe
            | Self::NetworkProbeHeavy
            | Self::Trim
            | Self::FuzzyFinder
            | Self::Surround => None,
        }
    }
}
