use super::Icon;

mod config;
mod extensions;
mod project;

pub(super) use extensions::EXTENSIONS;

pub(super) const FILENAME_TABLES: &[&[(&str, Icon)]] = &[project::FILENAMES, config::FILENAMES];

pub(super) fn filename_icon(name: &str) -> Option<Icon> {
    FILENAME_TABLES
        .iter()
        .flat_map(|table| table.iter())
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
        .map(|(_, icon)| *icon)
}

pub(super) fn extension_icon(extension: &str) -> Option<Icon> {
    EXTENSIONS
        .iter()
        .find(|(names, _)| {
            names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(extension))
        })
        .map(|(_, icon)| *icon)
}
