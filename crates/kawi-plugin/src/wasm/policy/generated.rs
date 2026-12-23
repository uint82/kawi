use super::ImportRule;
use crate::capability::Capability;

pub(crate) const WIT_VERSION: &str = "0.14.0";

#[rustfmt::skip]
pub const WASM_IMPORTS: &[ImportRule] = &[
    ImportRule { prefix: "kawi:plugin/types@0.14.0", capabilities: &[] },
    ImportRule { prefix: "kawi:plugin/editor-read@0.14.0", capabilities: &[Capability::EditorRead] },
    ImportRule { prefix: "kawi:plugin/editor-write@0.14.0", capabilities: &[Capability::EditorWrite] },
    ImportRule { prefix: "kawi:plugin/editor-buffers@0.14.0", capabilities: &[Capability::EditorBuffers] },
    ImportRule { prefix: "kawi:plugin/editor-buffers-write@0.14.0", capabilities: &[Capability::EditorBuffersWrite] },
    ImportRule { prefix: "kawi:plugin/editor-windows@0.14.0", capabilities: &[Capability::EditorWindows] },
    ImportRule { prefix: "kawi:plugin/editor-control@0.14.0", capabilities: &[Capability::EditorControl] },
    ImportRule { prefix: "kawi:plugin/options-read@0.14.0", capabilities: &[Capability::OptionsRead] },
    ImportRule { prefix: "kawi:plugin/options-write@0.14.0", capabilities: &[Capability::OptionsWrite] },
    ImportRule { prefix: "kawi:plugin/editor-schedule@0.14.0", capabilities: &[Capability::EditorSchedule] },
    ImportRule { prefix: "kawi:plugin/editor-variables@0.14.0", capabilities: &[Capability::EditorVariables] },
    ImportRule { prefix: "kawi:plugin/editor-execute@0.14.0", capabilities: &[Capability::EditorExecute] },
    ImportRule { prefix: "kawi:plugin/editor-commands@0.14.0", capabilities: &[Capability::EditorCommands] },
    ImportRule { prefix: "kawi:plugin/editor-keymaps@0.14.0", capabilities: &[Capability::EditorKeymaps] },
    ImportRule { prefix: "kawi:plugin/editor-autocmds@0.14.0", capabilities: &[Capability::EditorAutocmds] },
    ImportRule { prefix: "kawi:plugin/config-read@0.14.0", capabilities: &[] },
    ImportRule { prefix: "kawi:plugin/ui-message@0.14.0", capabilities: &[Capability::UiMessage] },
    ImportRule { prefix: "kawi:plugin/ui-prompt@0.14.0", capabilities: &[Capability::UiPrompt] },
    ImportRule { prefix: "kawi:plugin/ui-progress@0.14.0", capabilities: &[Capability::UiProgress] },
    ImportRule { prefix: "kawi:plugin/diagnostics-publish@0.14.0", capabilities: &[Capability::DiagnosticsPublish] },
    ImportRule { prefix: "kawi:plugin/editor-decorations@0.14.0", capabilities: &[Capability::EditorDecorations] },
    ImportRule { prefix: "kawi:plugin/editor-signs@0.14.0", capabilities: &[Capability::EditorDecorations] },
    ImportRule { prefix: "kawi:plugin/ui-statusline@0.14.0", capabilities: &[Capability::UiStatusline] },
    ImportRule { prefix: "kawi:plugin/ui-panel@0.14.0", capabilities: &[Capability::UiPanel] },
    ImportRule { prefix: "kawi:plugin/ui-overlay@0.14.0", capabilities: &[Capability::UiOverlay] },
    ImportRule { prefix: "kawi:plugin/ui-picker@0.14.0", capabilities: &[Capability::UiPicker] },
    ImportRule { prefix: "kawi:plugin/process-run@0.14.0", capabilities: &[Capability::ProcessSpawn] },
    ImportRule { prefix: "kawi:plugin/process-jobs@0.14.0", capabilities: &[Capability::ProcessSpawn] },
    ImportRule { prefix: "kawi:plugin/task-runner@0.14.0", capabilities: &[Capability::TaskRun] },
    ImportRule { prefix: "wasi:filesystem/", capabilities: &[Capability::FsRead, Capability::FsWrite] },
    ImportRule { prefix: "wasi:sockets/", capabilities: &[Capability::NetConnect] },
    ImportRule { prefix: "wasi:cli/", capabilities: &[] },
    ImportRule { prefix: "wasi:io/", capabilities: &[] },
    ImportRule { prefix: "wasi:clocks/", capabilities: &[] },
    ImportRule { prefix: "wasi:random/", capabilities: &[] },
];
