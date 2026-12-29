use super::binding::{Binding, KeyContext};
use super::chord::KeySequence;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum BindingOwner {
    Builtin,
    Plugin(String),
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BindingLayer {
    Default,
    Plugin,
    User,
}

impl BindingOwner {
    pub(crate) fn layer(&self) -> BindingLayer {
        match self {
            Self::Builtin => BindingLayer::Default,
            Self::Plugin(_) => BindingLayer::Plugin,
            Self::User => BindingLayer::User,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Declaration {
    pub(crate) owner: BindingOwner,
    pub(crate) binding: Binding,
}

impl Declaration {
    pub(crate) fn new(owner: BindingOwner, binding: Binding) -> Self {
        Self { owner, binding }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GroupLabel {
    pub(crate) mode: KeyContext,
    pub(crate) keys: KeySequence,
    pub(crate) label: String,
}
