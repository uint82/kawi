use crossterm::style::Color;
use std::path::Path;

mod files;
mod folders;
mod glyphs;

#[cfg(test)]
mod tests;

pub const ICON_CELLS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    pub glyph: &'static str,
    pub color: Option<Color>,
}

impl Icon {
    pub const fn colored(glyph: &'static str, color: Color) -> Self {
        Self {
            glyph,
            color: Some(color),
        }
    }

    pub const fn themed(glyph: &'static str) -> Self {
        Self { glyph, color: None }
    }
}

pub const GENERIC_FILE: Icon = Icon::themed(glyphs::FILE);
pub const GENERIC_FOLDER: Icon = Icon::themed(glyphs::FOLDER);
pub const OPEN_FOLDER: Icon = Icon::themed(glyphs::FOLDER_OPEN);
pub const SYMLINK: Icon = Icon::themed(glyphs::LINK);
pub const BRANCH: Icon = Icon::colored(glyphs::BRANCH, rgb(0xF5, 0x4D, 0x27));
pub const COMMIT: Icon = Icon::colored(glyphs::COMMIT, rgb(0xF5, 0x4D, 0x27));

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

pub fn for_dir(name: &str, expanded: bool) -> Icon {
    folders::folder_icon(name).unwrap_or(if expanded {
        OPEN_FOLDER
    } else {
        GENERIC_FOLDER
    })
}
