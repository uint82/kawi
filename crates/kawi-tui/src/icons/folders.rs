use super::{glyphs, rgb, Icon};

pub(super) const FOLDERS: &[(&str, Icon)] = &[
    (
        ".git",
        Icon::colored(glyphs::FOLDER_GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".github",
        Icon::colored(glyphs::FOLDER_GITHUB, rgb(0x6E, 0x54, 0x94)),
    ),
    (
        "node_modules",
        Icon::colored(glyphs::FOLDER_NPM, rgb(0xCB, 0x38, 0x37)),
    ),
    (
        ".config",
        Icon::colored(glyphs::FOLDER_CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
];

pub(super) fn folder_icon(name: &str) -> Option<Icon> {
    FOLDERS
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
        .map(|(_, icon)| *icon)
}
