use crate::app::App;
use crate::command::{CommandId, PluginCommandRegistration};
use crate::keymap::{Binding, BindingOwner, BindingSource, KeyContext, KeySequence};

pub(super) struct BindingSpec<'a> {
    mode: KeyContext,
    keys: &'a str,
    description: Option<&'a str>,
}

impl<'a> BindingSpec<'a> {
    pub(super) fn normal(keys: &'a str, description: Option<&'a str>) -> Self {
        Self {
            mode: KeyContext::Normal,
            keys,
            description,
        }
    }

    pub(super) fn visual(keys: &'a str, description: Option<&'a str>) -> Self {
        Self {
            mode: KeyContext::Visual,
            keys,
            description,
        }
    }

    pub(super) fn insert(keys: &'a str, description: Option<&'a str>) -> Self {
        Self {
            mode: KeyContext::Insert,
            keys,
            description,
        }
    }
}

pub(super) fn plugin_command(app: &mut App, name: &str, description: &str) -> CommandId {
    app.commands
        .register_plugin(PluginCommandRegistration {
            name: name.to_string(),
            aliases: Vec::new(),
            description: description.to_string(),
            plugin: "test".to_string(),
            target: 0,
        })
        .expect("register command")
}

pub(super) fn bind_plugin(app: &mut App, spec: BindingSpec<'_>, command: CommandId) {
    let keys = KeySequence::parse(spec.keys, &app.leaders).expect("parse keys");
    let binding = Binding::new(command, spec.mode, keys, BindingSource::Plugin)
        .with_description(spec.description.map(str::to_string));
    app.keymaps.bind(
        &app.commands,
        BindingOwner::Plugin("test".to_string()),
        binding,
    );
}

pub(super) fn breadcrumb(app: &App) -> String {
    app.overlay_data()
        .expect("overlay")
        .key_menu
        .as_ref()
        .expect("key menu")
        .breadcrumb
        .clone()
}

pub(super) fn hint(app: &App) -> Option<&'static str> {
    app.overlay_data()
        .expect("overlay")
        .key_menu
        .as_ref()
        .expect("key menu")
        .hint
}
