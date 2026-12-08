use super::super::{glyphs, rgb, Icon};

pub(super) const FILENAMES: &[(&str, Icon)] = &[
    (
        ".editorconfig",
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        ".prettierrc",
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        ".prettierignore",
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        ".eslintrc",
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        ".eslintignore",
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        ".babelrc",
        Icon::colored(glyphs::BABEL, rgb(0xF9, 0xDC, 0x3E)),
    ),
    (
        "babel.config.js",
        Icon::colored(glyphs::BABEL, rgb(0xF9, 0xDC, 0x3E)),
    ),
    (
        "babel.config.json",
        Icon::colored(glyphs::BABEL, rgb(0xF9, 0xDC, 0x3E)),
    ),
    (
        "vite.config.js",
        Icon::colored(glyphs::VITE, rgb(0x64, 0x6C, 0xFF)),
    ),
    (
        "vite.config.ts",
        Icon::colored(glyphs::VITE, rgb(0x64, 0x6C, 0xFF)),
    ),
    (
        "vite.config.mjs",
        Icon::colored(glyphs::VITE, rgb(0x64, 0x6C, 0xFF)),
    ),
    (
        "webpack.config.js",
        Icon::colored(glyphs::WEBPACK, rgb(0x1C, 0x78, 0xC0)),
    ),
    (
        "webpack.config.ts",
        Icon::colored(glyphs::WEBPACK, rgb(0x1C, 0x78, 0xC0)),
    ),
    (
        "next.config.js",
        Icon::colored(glyphs::NEXTJS, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "next.config.mjs",
        Icon::colored(glyphs::NEXTJS, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "next.config.ts",
        Icon::colored(glyphs::NEXTJS, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        "nuxt.config.js",
        Icon::colored(glyphs::NUXT, rgb(0x00, 0xDC, 0x82)),
    ),
    (
        "nuxt.config.ts",
        Icon::colored(glyphs::NUXT, rgb(0x00, 0xDC, 0x82)),
    ),
    (
        "gatsby-config.js",
        Icon::colored(glyphs::GATSBY, rgb(0x66, 0x33, 0x99)),
    ),
    (
        "gatsby-config.ts",
        Icon::colored(glyphs::GATSBY, rgb(0x66, 0x33, 0x99)),
    ),
    (
        "nest-cli.json",
        Icon::colored(glyphs::NESTJS, rgb(0xE0, 0x23, 0x4E)),
    ),
    (
        "firebase.json",
        Icon::colored(glyphs::FIREBASE, rgb(0xFF, 0xCA, 0x28)),
    ),
    (
        "vercel.json",
        Icon::colored(glyphs::VERCEL, rgb(0x8A, 0x8A, 0x8A)),
    ),
    (
        "netlify.toml",
        Icon::colored(glyphs::NETLIFY, rgb(0x00, 0xC7, 0xB7)),
    ),
    (
        "wrangler.toml",
        Icon::colored(glyphs::CLOUDFLARE, rgb(0xF3, 0x80, 0x20)),
    ),
    (
        "buildspec.yml",
        Icon::colored(glyphs::AWS, rgb(0xFF, 0x99, 0x00)),
    ),
    (
        "azure-pipelines.yml",
        Icon::colored(glyphs::AZURE, rgb(0x00, 0x78, 0xD4)),
    ),
    (
        "jenkinsfile",
        Icon::colored(glyphs::JENKINS, rgb(0xD3, 0x38, 0x33)),
    ),
    (
        "vagrantfile",
        Icon::colored(glyphs::VAGRANT, rgb(0x18, 0x68, 0xF2)),
    ),
    (
        "nginx.conf",
        Icon::colored(glyphs::NGINX, rgb(0x00, 0x96, 0x39)),
    ),
    ("justfile", Icon::themed(glyphs::CONFIG)),
    (".justfile", Icon::themed(glyphs::CONFIG)),
    (".env", Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F))),
    (
        ".env.example",
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        ".env.local",
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        ".env.development",
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        ".env.production",
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        ".env.test",
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        ".bashrc",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        ".bash_profile",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        ".profile",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        ".zshrc",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        ".zshenv",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        ".zprofile",
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (".vimrc", Icon::themed(glyphs::CONFIG)),
    ("init.vim", Icon::themed(glyphs::CONFIG)),
    ("_vimrc", Icon::themed(glyphs::CONFIG)),
    ("_gvimrc", Icon::themed(glyphs::CONFIG)),
    (
        "license",
        Icon::colored(glyphs::LICENSE, rgb(0xD0, 0xBF, 0x41)),
    ),
    (
        "license.md",
        Icon::colored(glyphs::LICENSE, rgb(0xD0, 0xBF, 0x41)),
    ),
    (
        "license.txt",
        Icon::colored(glyphs::LICENSE, rgb(0xD0, 0xBF, 0x41)),
    ),
    (
        "copying",
        Icon::colored(glyphs::LICENSE, rgb(0xD0, 0xBF, 0x41)),
    ),
    ("readme", Icon::themed(glyphs::README)),
    ("readme.md", Icon::themed(glyphs::README)),
    ("readme.rst", Icon::themed(glyphs::README)),
    ("readme.txt", Icon::themed(glyphs::README)),
    ("changelog", Icon::themed(glyphs::TEXT)),
    ("changelog.md", Icon::themed(glyphs::TEXT)),
    ("changes", Icon::themed(glyphs::TEXT)),
    (
        "flake.nix",
        Icon::colored(glyphs::NIX, rgb(0x7E, 0xBA, 0xE4)),
    ),
    (
        "default.nix",
        Icon::colored(glyphs::NIX, rgb(0x7E, 0xBA, 0xE4)),
    ),
    (
        "shell.nix",
        Icon::colored(glyphs::NIX, rgb(0x7E, 0xBA, 0xE4)),
    ),
];
