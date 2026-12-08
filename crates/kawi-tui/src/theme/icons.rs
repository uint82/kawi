use crossterm::style::Color;
use serde::Deserialize;

use super::color::parse_color;
use super::{Theme, ThemeError};
use crate::icons::{Icon, IconRole};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IconTheme {
    default: Option<Color>,
    file: Option<Color>,
    folder: Option<Color>,
    folder_open: Option<Color>,
    symlink: Option<Color>,
    branch: Option<Color>,
    commit: Option<Color>,
}

impl IconTheme {
    pub fn color(&self, role: IconRole) -> Option<Color> {
        let role = match role {
            IconRole::File => self.file,
            IconRole::Folder => self.folder,
            IconRole::FolderOpen => self.folder_open,
            IconRole::Symlink => self.symlink,
            IconRole::Branch => self.branch,
            IconRole::Commit => self.commit,
        };
        role.or(self.default)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IconsFile {
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    folder_open: Option<String>,
    #[serde(default)]
    symlink: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    commit: Option<String>,
}

impl Theme {
    pub fn icon_color(&self, icon: Icon) -> Color {
        self.icon_override(icon)
            .or(icon.color)
            .unwrap_or(self.base.foreground)
    }

    pub fn icon_override(&self, icon: Icon) -> Option<Color> {
        self.icons.color(icon.role)
    }
}

pub(super) fn parse(file: Option<IconsFile>) -> Result<IconTheme, ThemeError> {
    let Some(file) = file else {
        return Ok(IconTheme::default());
    };
    Ok(IconTheme {
        default: parse_optional("icons.default", file.default)?,
        file: parse_optional("icons.file", file.file)?,
        folder: parse_optional("icons.folder", file.folder)?,
        folder_open: parse_optional("icons.folder_open", file.folder_open)?,
        symlink: parse_optional("icons.symlink", file.symlink)?,
        branch: parse_optional("icons.branch", file.branch)?,
        commit: parse_optional("icons.commit", file.commit)?,
    })
}

fn parse_optional(key: &str, value: Option<String>) -> Result<Option<Color>, ThemeError> {
    value.map(|value| parse_color(key, &value)).transpose()
}
