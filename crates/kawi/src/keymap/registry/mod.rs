use super::binding::{Binding, KeyContext};
use super::chord::{KeyChord, KeySequence};
use super::declaration::{BindingOwner, Declaration, GroupLabel};
use super::defaults;
use crate::command::CommandRegistry;

mod build;
mod index;

#[cfg(test)]
pub(crate) use index::MaskReason;
pub(crate) use index::{Candidate, EffectiveIndex, PendingPolicy};

use build::build_index;

struct PluginLayer {
    name: String,
    declarations: Vec<Declaration>,
}

pub(crate) struct KeymapRegistry {
    leaders: Vec<KeyChord>,
    defaults: Vec<Declaration>,
    group_labels: Vec<GroupLabel>,
    plugins: Vec<PluginLayer>,
    user: Vec<Declaration>,
    revision: u64,
    index: EffectiveIndex,
}

impl KeymapRegistry {
    pub(crate) fn new(commands: &CommandRegistry) -> Self {
        let leaders = super::default_leaders();
        let layer = defaults::build(commands, &leaders);
        let mut registry = Self {
            leaders,
            defaults: layer.declarations,
            group_labels: layer.group_labels,
            plugins: Vec::new(),
            user: Vec::new(),
            revision: 0,
            index: EffectiveIndex::default(),
        };
        registry.index = registry.build_index(commands);
        registry
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn effective(&self) -> &EffectiveIndex {
        &self.index
    }

    pub(crate) fn configured_bindings(&self) -> Vec<&Binding> {
        self.plugins
            .iter()
            .flat_map(|layer| layer.declarations.iter())
            .chain(self.user.iter())
            .map(|declaration| &declaration.binding)
            .collect()
    }

    pub(crate) fn owner_at(&self, mode: KeyContext, keys: &[KeyChord]) -> Option<&BindingOwner> {
        self.all_declarations()
            .into_iter()
            .rev()
            .find(|declaration| declaration.binding.matches(mode, keys))
            .map(|declaration| &declaration.owner)
    }

    pub(crate) fn set_leaders(&mut self, commands: &CommandRegistry, leaders: Vec<KeyChord>) {
        if self.leaders == leaders {
            return;
        }
        self.leaders = leaders;
        let layer = defaults::build(commands, &self.leaders);
        self.defaults = layer.declarations;
        self.group_labels = layer.group_labels;
        self.rebuild(commands);
    }

    #[cfg(test)]
    pub(crate) fn register_plugin(&mut self, plugin: &str) {
        ensure_plugin_layer(&mut self.plugins, plugin);
    }

    pub(crate) fn bind(
        &mut self,
        commands: &CommandRegistry,
        owner: BindingOwner,
        binding: Binding,
    ) {
        let changed = match owner {
            BindingOwner::Builtin => upsert_declaration(
                &mut self.defaults,
                Declaration::new(BindingOwner::Builtin, binding),
            ),
            BindingOwner::Plugin(name) => {
                let declaration = Declaration::new(BindingOwner::Plugin(name.clone()), binding);
                let layer = ensure_plugin_layer(&mut self.plugins, &name);
                upsert_declaration(&mut layer.declarations, declaration)
            }
            BindingOwner::User => upsert_declaration(
                &mut self.user,
                Declaration::new(BindingOwner::User, binding),
            ),
        };
        if changed {
            self.rebuild(commands);
        }
    }

    pub(crate) fn unbind(
        &mut self,
        commands: &CommandRegistry,
        owner: &BindingOwner,
        mode: KeyContext,
        keys: &KeySequence,
    ) {
        let changed = match owner {
            BindingOwner::Builtin => remove_declaration(&mut self.defaults, mode, keys),
            BindingOwner::Plugin(name) => self
                .plugins
                .iter_mut()
                .find(|layer| layer.name == *name)
                .is_some_and(|layer| remove_declaration(&mut layer.declarations, mode, keys)),
            BindingOwner::User => remove_declaration(&mut self.user, mode, keys),
        };
        if changed {
            self.rebuild(commands);
        }
    }

    pub(crate) fn remove_plugin(&mut self, commands: &CommandRegistry, plugin: &str) {
        let Some(position) = self.plugins.iter().position(|layer| layer.name == plugin) else {
            return;
        };
        let layer = self.plugins.remove(position);
        if !layer.declarations.is_empty() {
            self.rebuild(commands);
        }
    }

    pub(crate) fn replace_bindings(
        &mut self,
        commands: &CommandRegistry,
        owner: BindingOwner,
        bindings: Vec<Binding>,
    ) {
        let changed = match owner {
            BindingOwner::Builtin => {
                let declarations = declarations_for(BindingOwner::Builtin, bindings);
                replace_declarations(&mut self.defaults, declarations)
            }
            BindingOwner::User => {
                let declarations = declarations_for(BindingOwner::User, bindings);
                replace_declarations(&mut self.user, declarations)
            }
            BindingOwner::Plugin(name) => {
                let declarations = declarations_for(BindingOwner::Plugin(name.clone()), bindings);
                replace_plugin_declarations(&mut self.plugins, &name, declarations)
            }
        };
        if changed {
            self.rebuild(commands);
        }
    }

    fn all_declarations(&self) -> Vec<&Declaration> {
        self.defaults
            .iter()
            .chain(
                self.plugins
                    .iter()
                    .flat_map(|layer| layer.declarations.iter()),
            )
            .chain(self.user.iter())
            .collect()
    }

    fn build_index(&self, commands: &CommandRegistry) -> EffectiveIndex {
        let declarations = self.all_declarations();
        build_index(
            self.revision,
            &declarations,
            &self.group_labels,
            &self.leaders,
            commands,
        )
    }

    fn rebuild(&mut self, commands: &CommandRegistry) {
        self.revision = self.revision.wrapping_add(1);
        let index = self.build_index(commands);
        self.index = index;
    }
}

fn ensure_plugin_layer<'a>(plugins: &'a mut Vec<PluginLayer>, name: &str) -> &'a mut PluginLayer {
    let position = match plugins.iter().position(|layer| layer.name == name) {
        Some(position) => position,
        None => {
            plugins.push(PluginLayer {
                name: name.to_string(),
                declarations: Vec::new(),
            });
            plugins.len() - 1
        }
    };
    &mut plugins[position]
}

fn upsert_declaration(declarations: &mut Vec<Declaration>, declaration: Declaration) -> bool {
    if let Some(existing) = declarations.iter_mut().find(|item| {
        item.binding.mode == declaration.binding.mode
            && item.binding.keys == declaration.binding.keys
    }) {
        if *existing == declaration {
            return false;
        }
        *existing = declaration;
        return true;
    }
    declarations.push(declaration);
    true
}

fn remove_declaration(
    declarations: &mut Vec<Declaration>,
    mode: KeyContext,
    keys: &KeySequence,
) -> bool {
    let before = declarations.len();
    declarations.retain(|item| item.binding.mode != mode || item.binding.keys != *keys);
    declarations.len() != before
}

fn declarations_for(owner: BindingOwner, bindings: Vec<Binding>) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    for binding in bindings {
        upsert_declaration(&mut declarations, Declaration::new(owner.clone(), binding));
    }
    declarations
}

fn replace_declarations(target: &mut Vec<Declaration>, declarations: Vec<Declaration>) -> bool {
    if *target == declarations {
        return false;
    }
    *target = declarations;
    true
}

fn replace_plugin_declarations(
    plugins: &mut Vec<PluginLayer>,
    name: &str,
    declarations: Vec<Declaration>,
) -> bool {
    let Some(position) = plugins.iter().position(|layer| layer.name == name) else {
        if declarations.is_empty() {
            return false;
        }
        plugins.push(PluginLayer {
            name: name.to_string(),
            declarations,
        });
        return true;
    };
    replace_declarations(&mut plugins[position].declarations, declarations)
}
