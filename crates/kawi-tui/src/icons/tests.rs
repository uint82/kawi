use std::collections::BTreeSet;

use kawi_completion::CompletionKind;

use super::*;
use crate::text::display_width;

fn all_icons() -> Vec<Icon> {
    let mut icons = vec![
        GENERIC_FILE,
        GENERIC_FOLDER,
        OPEN_FOLDER,
        SYMLINK,
        BRANCH,
        COMMIT,
    ];
    icons.extend(files::EXTENSIONS.iter().map(|(_, icon)| *icon));
    for table in files::FILENAME_TABLES {
        icons.extend(table.iter().map(|(_, icon)| *icon));
    }
    icons.extend(folders::FOLDERS.iter().map(|(_, icon)| *icon));
    icons.extend(CompletionKind::ALL.map(for_completion));
    icons
}

#[test]
fn every_icon_takes_one_cell() {
    for icon in all_icons() {
        assert_eq!(display_width(icon.glyph), 1, "{}", icon.glyph);
    }
}

#[test]
fn extensions_are_unique() {
    let mut seen = BTreeSet::new();
    for (names, _) in files::EXTENSIONS {
        for name in *names {
            assert!(seen.insert(name.to_ascii_lowercase()), "{name}");
        }
    }
}

#[test]
fn filenames_are_unique() {
    let mut seen = BTreeSet::new();
    for table in files::FILENAME_TABLES {
        for (name, _) in *table {
            assert!(seen.insert(name.to_ascii_lowercase()), "{name}");
        }
    }
}

#[test]
fn exact_filenames_take_precedence_over_extensions() {
    assert_eq!(for_file("Cargo.toml").glyph, glyphs::RUST);
    assert_eq!(for_file("README.md").glyph, glyphs::README);
    assert_eq!(for_file("package-lock.json").glyph, glyphs::NPM);
    assert_eq!(for_file("yarn.lock").glyph, glyphs::YARN);
    assert_eq!(for_file("pnpm-lock.yaml").glyph, glyphs::PNPM);
    assert_eq!(for_file("Cargo.lock").glyph, glyphs::RUST);
    assert_eq!(for_file("random.lock").glyph, glyphs::LOCK);
}

#[test]
fn filenames_and_extensions_ignore_case() {
    assert_eq!(for_file("DOCKERFILE").glyph, glyphs::DOCKER);
    assert_eq!(for_file("MAIN.RS").glyph, glyphs::RUST);
    assert_eq!(for_file("Cargo.TOML").glyph, glyphs::RUST);
}

#[test]
fn paths_use_the_file_name() {
    assert_eq!(for_path("src/main.rs").glyph, glyphs::RUST);
    assert_eq!(for_path("README.md").glyph, glyphs::README);
    assert_eq!(for_path("").glyph, glyphs::FILE);
}

#[test]
fn unknown_files_fall_back_to_the_generic_icon() {
    let icon = for_file("archive.unknown");
    assert_eq!(icon, GENERIC_FILE);
    assert_eq!(icon.color, None);
}

#[test]
fn icons_carry_their_role() {
    assert_eq!(for_file("main.rs").role, IconRole::File);
    assert_eq!(for_dir("src", false).role, IconRole::Folder);
    assert_eq!(for_dir("src", true).role, IconRole::FolderOpen);
    assert_eq!(SYMLINK.role, IconRole::Symlink);
    assert_eq!(BRANCH.role, IconRole::Branch);
    assert_eq!(COMMIT.role, IconRole::Commit);
}

#[test]
fn folders_show_open_and_closed_glyphs() {
    assert_eq!(for_dir("src", false).glyph, glyphs::FOLDER);
    assert_eq!(for_dir("src", true).glyph, glyphs::FOLDER_OPEN);
}

#[test]
fn known_folders_use_their_own_glyph() {
    assert_eq!(for_dir(".git", false).glyph, glyphs::FOLDER_GIT);
    assert_eq!(for_dir(".github", true).glyph, glyphs::FOLDER_GITHUB);
    assert_eq!(for_dir("node_modules", false).glyph, glyphs::FOLDER_NPM);
}

#[test]
fn completion_kinds_use_symbol_glyphs() {
    assert_eq!(
        for_completion(CompletionKind::Function).glyph,
        glyphs::SYMBOL_FUNCTION
    );
    assert_eq!(
        for_completion(CompletionKind::Class).glyph,
        glyphs::SYMBOL_CLASS
    );
    assert_eq!(
        for_completion(CompletionKind::Constructor).glyph,
        glyphs::SYMBOL_CLASS
    );
    assert_eq!(
        for_completion(CompletionKind::TypeParameter).glyph,
        glyphs::SYMBOL_PARAMETER
    );
}
