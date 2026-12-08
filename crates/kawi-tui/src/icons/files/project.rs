use super::super::{glyphs, rgb, Icon};

pub(super) const FILENAMES: &[(&str, Icon)] = &[
    (
        ".dockerignore",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "dockerfile",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "dockerfile.dev",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "dockerfile.prod",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "docker-compose.yml",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "docker-compose.yaml",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "compose.yml",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "compose.yaml",
        Icon::colored(glyphs::DOCKER, rgb(0x24, 0x96, 0xED)),
    ),
    (
        "makefile",
        Icon::colored(glyphs::MAKE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "gnumakefile",
        Icon::colored(glyphs::MAKE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "cmakelists.txt",
        Icon::colored(glyphs::CMAKE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "build.gradle",
        Icon::colored(glyphs::GRADLE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "build.gradle.kts",
        Icon::colored(glyphs::GRADLE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "settings.gradle",
        Icon::colored(glyphs::GRADLE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "settings.gradle.kts",
        Icon::colored(glyphs::GRADLE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "pom.xml",
        Icon::colored(glyphs::MAVEN, rgb(0xC7, 0x1A, 0x36)),
    ),
    (
        "cargo.toml",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        "cargo.lock",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        "rust-toolchain",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        "rust-toolchain.toml",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        "rustfmt.toml",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        ".rustfmt.toml",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    (
        "clippy.toml",
        Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84)),
    ),
    ("go.mod", Icon::colored(glyphs::GO, rgb(0x00, 0xAD, 0xD8))),
    ("go.sum", Icon::colored(glyphs::GO, rgb(0x00, 0xAD, 0xD8))),
    ("go.work", Icon::colored(glyphs::GO, rgb(0x00, 0xAD, 0xD8))),
    (
        "go.work.sum",
        Icon::colored(glyphs::GO, rgb(0x00, 0xAD, 0xD8)),
    ),
    (
        "package.json",
        Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37)),
    ),
    (
        "package-lock.json",
        Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37)),
    ),
    (
        "npm-shrinkwrap.json",
        Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37)),
    ),
    (".npmrc", Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37))),
    (".nvmrc", Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37))),
    (
        "yarn.lock",
        Icon::colored(glyphs::YARN, rgb(0x2C, 0x8E, 0xBB)),
    ),
    (
        "pnpm-lock.yaml",
        Icon::colored(glyphs::PNPM, rgb(0xF6, 0x92, 0x20)),
    ),
    (
        "bun.lockb",
        Icon::colored(glyphs::NPM, rgb(0xCB, 0x38, 0x37)),
    ),
    (
        "tsconfig.json",
        Icon::colored(glyphs::TYPESCRIPT, rgb(0x31, 0x78, 0xC6)),
    ),
    (
        "jsconfig.json",
        Icon::colored(glyphs::JAVASCRIPT, rgb(0xF7, 0xDF, 0x1E)),
    ),
    (
        "pyproject.toml",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "requirements.txt",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "setup.py",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "setup.cfg",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "pipfile",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "pipfile.lock",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "poetry.lock",
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        "gemfile",
        Icon::colored(glyphs::RUBY, rgb(0xCC, 0x34, 0x2D)),
    ),
    (
        "gemfile.lock",
        Icon::colored(glyphs::RUBY, rgb(0xCC, 0x34, 0x2D)),
    ),
    (
        "rakefile",
        Icon::colored(glyphs::RUBY, rgb(0xCC, 0x34, 0x2D)),
    ),
    (
        "composer.json",
        Icon::colored(glyphs::PHP, rgb(0x77, 0x7B, 0xB4)),
    ),
    (
        "composer.lock",
        Icon::colored(glyphs::PHP, rgb(0x77, 0x7B, 0xB4)),
    ),
    (
        ".gitignore",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".gitattributes",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".gitmodules",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".gitconfig",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".git-blame-ignore-revs",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".mailmap",
        Icon::colored(glyphs::GIT, rgb(0xF5, 0x4D, 0x27)),
    ),
    (
        ".gitlab-ci.yml",
        Icon::colored(glyphs::GITLAB, rgb(0xFC, 0x6D, 0x26)),
    ),
];
