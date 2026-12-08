use crossterm::style::Color;
use std::path::Path;

mod completion;
mod files;
mod folders;
mod glyphs;

#[cfg(test)]
mod tests;

pub const ICON_CELLS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconRole {
    File,
    Folder,
    FolderOpen,
    Symlink,
    Branch,
    Commit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    pub glyph: &'static str,
    pub color: Option<Color>,
    pub role: IconRole,
}

impl Icon {
    pub const fn colored(glyph: &'static str, color: Color) -> Self {
        Self::colored_role(glyph, color, IconRole::File)
    }

    pub const fn themed(glyph: &'static str) -> Self {
        Self::themed_role(glyph, IconRole::File)
    }

    pub const fn colored_role(glyph: &'static str, color: Color, role: IconRole) -> Self {
        Self {
            glyph,
            color: Some(color),
            role,
        }
    }

    pub const fn themed_role(glyph: &'static str, role: IconRole) -> Self {
        Self {
            glyph,
            color: None,
            role,
        }
    }

    pub const fn with_role(self, role: IconRole) -> Self {
        Self {
            glyph: self.glyph,
            color: self.color,
            role,
        }
    }
}

pub const GENERIC_FILE: Icon = Icon::themed_role(glyphs::FILE, IconRole::File);
pub const GENERIC_FOLDER: Icon = Icon::themed_role(glyphs::FOLDER, IconRole::Folder);
pub const OPEN_FOLDER: Icon = Icon::themed_role(glyphs::FOLDER_OPEN, IconRole::FolderOpen);
pub const SYMLINK: Icon = Icon::themed_role(glyphs::LINK, IconRole::Symlink);
pub const BRANCH: Icon =
    Icon::colored_role(glyphs::BRANCH, rgb(0xF5, 0x4D, 0x27), IconRole::Branch);
pub const COMMIT: Icon =
    Icon::colored_role(glyphs::COMMIT, rgb(0xF5, 0x4D, 0x27), IconRole::Commit);

pub(super) const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb {
        r: red,
        g: green,
        b: blue,
    }
}

pub fn for_path(path: &str) -> Icon {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map_or(GENERIC_FILE, for_file)
}

pub fn for_file(name: &str) -> Icon {
    if let Some(icon) = files::filename_icon(name) {
        return icon;
    }
    if let Some(extension) = Path::new(name).extension().and_then(|value| value.to_str()) {
        if let Some(icon) = files::extension_icon(extension) {
            return icon;
        }
    }
    GENERIC_FILE
}

pub fn for_completion(kind: kawi_completion::CompletionKind) -> Icon {
    completion::for_kind(kind)
}

pub fn for_dir(name: &str, expanded: bool) -> Icon {
    let role = if expanded {
        IconRole::FolderOpen
    } else {
        IconRole::Folder
    };
    folders::folder_icon(name)
        .unwrap_or(if expanded {
            OPEN_FOLDER
        } else {
            GENERIC_FOLDER
        })
        .with_role(role)
}
