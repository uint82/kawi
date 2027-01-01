use std::fmt;
use std::path::PathBuf;

use serde_json::Value;

use crate::capability::Capability;
use crate::error::PluginError;

#[derive(Debug)]
pub enum ScriptedHostError {
    Io(std::io::Error),
    NoPlugin(PathBuf),
    LoadFailure(String),
    MultiplePlugins(usize),
    Plugin(PluginError),
    TimedOut,
    UndeclaredCapability(Capability),
}

impl fmt::Display for ScriptedHostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::NoPlugin(directory) => {
                write!(
                    formatter,
                    "no plugin found in directory {}",
                    directory.display()
                )
            }
            Self::LoadFailure(message) => write!(formatter, "cannot load plugin: {message}"),
            Self::MultiplePlugins(count) => {
                write!(formatter, "expected one plugin, found {count}")
            }
            Self::Plugin(error) => write!(formatter, "{error}"),
            Self::TimedOut => write!(formatter, "invocation timed out"),
            Self::UndeclaredCapability(capability) => {
                write!(
                    formatter,
                    "cannot revoke undeclared capability: {}",
                    capability.name()
                )
            }
        }
    }
}

impl std::error::Error for ScriptedHostError {}

impl From<std::io::Error> for ScriptedHostError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<PluginError> for ScriptedHostError {
    fn from(error: PluginError) -> Self {
        Self::Plugin(error)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettleOutcome {
    Waiting,
    Finished(Result<Value, PluginError>),
    TimedOut,
}
